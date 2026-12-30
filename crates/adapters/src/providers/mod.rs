mod feeds;
mod http;
mod schedule;
#[cfg(test)]
mod tests;

use crate::Library;
use game_library::{OnlineGame, OnlineStore, Platform};
use reqwest::Client;
use sqlx::{query, query_as};
use tokio::sync::{Mutex, watch};
pub use tokio_util::sync::CancellationToken;

#[derive(Debug, PartialEq, Eq)]
pub enum RefreshError {
    Offline,
    Cancelled,
    InvalidAccount,
    Transport,
    Status(u16),
    RetryAt(u64),
    Limit,
    InvalidResponse,
    Conflict,
    Storage,
}

impl From<sqlx::Error> for RefreshError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

use RefreshError as Error;
type Result<T> = std::result::Result<T, Error>;

#[derive(Default, Debug)]
pub struct Refresh {
    /// Includes already known games in the overlap.
    pub processed: usize,
    pub skipped: usize,
    pub more: bool,
}

/// Share one instance across all manual and scheduled refreshes in the desktop.
pub struct Providers {
    client: Client,
    online: watch::Sender<Option<CancellationToken>>,
    lichess: Mutex<()>,
    chess: Mutex<()>,
    scheduled: Mutex<()>,
    #[cfg(any(test, feature = "loopback-tests"))]
    origin: Option<String>,
}

impl Providers {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(std::time::Duration::from_secs(30))
            .user_agent(concat!("Tempo/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| Error::Transport)?;
        Ok(Self {
            client,
            online: watch::channel(None).0,
            lichess: Mutex::new(()),
            chess: Mutex::new(()),
            scheduled: Mutex::new(()),
            #[cfg(any(test, feature = "loopback-tests"))]
            origin: None,
        })
    }

    #[cfg(feature = "loopback-tests")]
    pub fn loopback(port: u16) -> Result<Self> {
        let mut providers = Self::new()?;
        providers.origin = Some(format!("http://127.0.0.1:{port}"));
        Ok(providers)
    }

    pub fn offline(&self) -> bool {
        self.online.borrow().is_none()
    }

    pub fn set_offline(&self, offline: bool) {
        self.online.send_modify(|current| {
            if offline {
                if let Some(token) = current.take() {
                    token.cancel();
                }
            } else {
                current.get_or_insert_with(CancellationToken::new);
            }
        });
    }

    pub async fn refresh(
        &self,
        db: &Library,
        platform: Platform,
        username: &str,
        cancel: &CancellationToken,
    ) -> Result<Refresh> {
        if !platform.valid_username(username) {
            return Err(Error::InvalidAccount);
        }
        let job = Job {
            providers: self,
            db,
            platform,
            username,
            cancel,
            offline: self.online.borrow().clone().ok_or(Error::Offline)?,
        };
        let host = match platform {
            Platform::Lichess => &self.lichess,
            Platform::ChessCom => &self.chess,
        };
        let _guard = job.interruptible(host.lock()).await?;
        let (position, paging) = job.cursor().await?;
        match platform {
            Platform::Lichess => job.lichess(position, paging).await,
            Platform::ChessCom => job.chess(position).await,
        }
    }
}

struct Job<'a> {
    providers: &'a Providers,
    db: &'a Library,
    platform: Platform,
    username: &'a str,
    cancel: &'a CancellationToken,
    offline: CancellationToken,
}

impl Job<'_> {
    async fn interruptible<T>(&self, work: impl Future<Output = T>) -> Result<T> {
        tokio::select! {
            biased;
            _ = self.offline.cancelled() => Err(Error::Offline),
            _ = self.cancel.cancelled() => Err(Error::Cancelled),
            output = work => Ok(output),
        }
    }

    async fn cursor(&self) -> Result<(i64, bool)> {
        Ok(query_as(
            "SELECT position,paging FROM sync_cursors c JOIN accounts a ON a.id=c.account_id
                     WHERE platform=? AND username=?",
        )
        .bind(self.platform.name())
        .bind(self.username)
        .fetch_optional(&self.db.0)
        .await?
        .unwrap_or_default())
    }

    async fn checkpoint(&self, position: i64, paging: bool) -> Result<()> {
        self.interruptible(std::future::ready(())).await?;
        let mut tx = self.db.0.begin_with("BEGIN IMMEDIATE").await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO accounts(platform,username) VALUES(?,?)
            ON CONFLICT(platform,username) DO UPDATE SET username=accounts.username RETURNING id",
        )
        .bind(self.platform.name())
        .bind(self.username)
        .fetch_one(&mut *tx)
        .await?;
        let changed = query("INSERT INTO sync_cursors VALUES(?,?,?)
            ON CONFLICT(account_id) DO UPDATE SET position=excluded.position,paging=excluded.paging
            WHERE position<excluded.position OR (position=excluded.position AND paging<>excluded.paging)")
            .bind(id).bind(position).bind(paging).execute(&mut *tx).await?;
        if changed.rows_affected() != 0 {
            query("UPDATE collection_state SET revision=revision+1")
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, id: &str, pgn: &str, report: &mut Refresh) -> Result<()> {
        self.interruptible(std::future::ready(())).await?;
        let game = OnlineGame::prepare(self.platform, self.username, id, pgn)
            .map_err(|_| Error::InvalidResponse)?;
        self.db.save_online(&game).await?.ok_or(Error::Conflict)?;
        report.processed += 1;
        Ok(())
    }
}
