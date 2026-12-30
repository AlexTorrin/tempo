use adapters::{CancellationToken, Library, Providers, Refresh, RefreshError};
use game_library::Platform;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use tokio::sync::{Mutex, MutexGuard};
use ts_rs::TS;

#[derive(Deserialize, Serialize, TS, Clone, Copy)]
pub enum Site {
    Lichess,
    ChessCom,
}

impl From<Site> for Platform {
    fn from(site: Site) -> Self {
        match site {
            Site::Lichess => Self::Lichess,
            Site::ChessCom => Self::ChessCom,
        }
    }
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum AccountAction {
    Offline,
    Online,
    Configure {
        site: Site,
        username: String,
        connected: bool,
    },
    Refresh {
        site: Site,
        username: String,
    },
}

#[derive(Serialize, TS)]
pub struct AccountRow {
    site: Site,
    username: String,
    white: String,
    black: String,
}

pub async fn rows(db: &Library) -> Result<Vec<AccountRow>, ()> {
    Ok(db
        .accounts()
        .await
        .map_err(|_| ())?
        .into_iter()
        .map(|a| AccountRow {
            site: match a.platform {
                Platform::Lichess => Site::Lichess,
                Platform::ChessCom => Site::ChessCom,
            },
            username: a.username,
            white: a.white.to_string(),
            black: a.black.to_string(),
        })
        .collect())
}

#[derive(Serialize, TS)]
pub enum AccountResult {
    Offline,
    Online,
    Connected,
    Disconnected,
    Unchanged,
    Stale,
    InvalidAccount,
    Interrupted,
    NetworkFailure,
    ProviderData,
    StorageFailure,
    Http(u16),
    RetryAt(String),
    Refreshed {
        processed: usize,
        skipped: usize,
        more: bool,
    },
}

use AccountResult as Outcome;
impl From<Result<Refresh, RefreshError>> for Outcome {
    fn from(result: Result<Refresh, RefreshError>) -> Self {
        use RefreshError as E;
        match result {
            Ok(Refresh {
                processed,
                skipped,
                more,
            }) => Self::Refreshed {
                processed,
                skipped,
                more,
            },
            Err(E::Offline | E::Cancelled) => Self::Interrupted,
            Err(E::InvalidAccount) => Self::InvalidAccount,
            Err(E::Status(code)) => Self::Http(code),
            Err(E::RetryAt(t)) => Self::RetryAt(t.to_string()),
            Err(E::Transport) => Self::NetworkFailure,
            Err(E::Storage) => Self::StorageFailure,
            Err(E::Conflict | E::InvalidResponse | E::Limit) => Self::ProviderData,
        }
    }
}

#[derive(Default)]
pub struct Accounts {
    providers: OnceLock<Providers>,
    gate: Mutex<()>,
}

impl Accounts {
    pub fn offline(&self) -> bool {
        self.providers.get().is_none_or(Providers::offline)
    }

    pub async fn drain(&self) -> MutexGuard<'_, ()> {
        if let Some(api) = self.providers.get() {
            api.set_offline(true);
        }
        let guard = self.gate.lock().await;
        // An enable request may have been initializing the client.
        if let Some(api) = self.providers.get() {
            api.set_offline(true);
        }
        guard
    }

    pub async fn run(
        &self,
        db: &Library,
        revision: i64,
        action: &AccountAction,
    ) -> Result<Outcome, ()> {
        if matches!(action, AccountAction::Offline) {
            drop(self.drain().await);
            return Ok(Outcome::Offline);
        }
        let Ok(_guard) = self.gate.try_lock() else {
            return Ok(Outcome::Stale);
        };
        match action {
            AccountAction::Offline => unreachable!(),
            AccountAction::Configure {
                site,
                username,
                connected,
            } => {
                let platform = Platform::from(*site);
                if !platform.valid_username(username) {
                    return Ok(Outcome::InvalidAccount);
                }
                Ok(
                    match db
                        .configure_account(revision, platform, username, *connected)
                        .await
                        .map_err(|_| ())?
                    {
                        None => Outcome::Stale,
                        Some(false) => Outcome::Unchanged,
                        Some(true) if *connected => Outcome::Connected,
                        Some(true) => Outcome::Disconnected,
                    },
                )
            }
            _ if db.summary().await.map_err(|_| ())?.revision != revision => Ok(Outcome::Stale),
            AccountAction::Online => {
                if self.providers.get().is_none() {
                    let Ok(api) = Providers::new() else {
                        return Ok(Outcome::NetworkFailure);
                    };
                    let _ = self.providers.set(api);
                }
                self.providers.get().ok_or(())?.set_offline(false);
                Ok(Outcome::Online)
            }
            AccountAction::Refresh { site, username } => {
                let Some(api) = self.providers.get().filter(|api| !api.offline()) else {
                    return Ok(Outcome::Interrupted);
                };
                let platform = Platform::from(*site);
                let account = db
                    .accounts()
                    .await
                    .map_err(|_| ())?
                    .into_iter()
                    .find(|a| a.platform == platform && a.username == *username);
                let Some(a) = account else {
                    return Ok(Outcome::InvalidAccount);
                };
                Ok(api
                    .refresh(db, platform, &a.username, &CancellationToken::new())
                    .await
                    .into())
            }
        }
    }
}

#[cfg(test)]
mod tests;
