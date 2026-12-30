use crate::background::{Progress, Quick};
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
    PauseQuick,
    StartQuick {
        nodes: u32,
    },
    Schedule {
        site: Site,
        username: String,
        minutes: Option<u16>,
    },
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
    id: String,
    minutes: Option<u16>,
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
            id: a.id.to_string(),
            minutes: a.sync_minutes.map(|m| m as u16),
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
    Scheduled,
    InvalidSchedule,
    QuickStarted,
    QuickPaused,
    SelectEngine,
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
    pub models: crate::models::Models,
    pub quick: Quick,
    pub shutdown: CancellationToken,
    scheduled: Mutex<Option<CancellationToken>>,
    sync_failed: std::sync::atomic::AtomicBool,
    controls: Mutex<()>,
    providers: OnceLock<Providers>,
    gate: Mutex<()>,
}

impl Accounts {
    pub async fn progress(&self, db: &Library) -> Result<Progress, ()> {
        let mut status = self.quick.progress(db).await?;
        status.syncing = self.scheduled.lock().await.is_some();
        status.sync_failed = self.sync_failed.load(std::sync::atomic::Ordering::Relaxed);
        Ok(status)
    }

    pub async fn tick(&self, db: &Library) {
        let Some(api) = self.providers.get().filter(|api| !api.offline()) else {
            return;
        };
        let mut scheduled = self.scheduled.lock().await;
        let Ok(_guard) = self.gate.try_lock() else {
            return;
        };
        let token = self.shutdown.child_token();
        *scheduled = Some(token.clone());
        drop(scheduled);
        let result = api.sync_tick(db, &token).await;
        *self.scheduled.lock().await = None;
        if !matches!(
            result,
            Ok(None) | Err(RefreshError::Offline | RefreshError::Cancelled)
        ) {
            self.sync_failed
                .store(result.is_err(), std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub async fn close(&self) {
        self.shutdown.cancel();
        self.models.stop().await;
        drop(self.stop_all().await);
    }

    pub async fn stop_all(&self) -> (MutexGuard<'_, ()>, MutexGuard<'_, ()>) {
        let controls = self.controls.lock().await;
        let (network, ()) = tokio::join!(self.drain(), self.quick.pause());
        self.sync_failed
            .store(false, std::sync::atomic::Ordering::Relaxed);
        (controls, network)
    }

    async fn foreground(&self) -> Option<MutexGuard<'_, ()>> {
        let scheduled = self.scheduled.lock().await;
        if let Some(token) = scheduled.as_ref() {
            token.cancel();
            drop(scheduled);
            return Some(self.gate.lock().await);
        }
        self.gate.try_lock().ok()
    }

    pub fn offline(&self) -> bool {
        self.providers.get().is_none_or(Providers::offline)
    }

    pub async fn drain(&self) -> MutexGuard<'_, ()> {
        if let Some(api) = self.providers.get() {
            api.set_offline(true);
        }
        self.models.offline().await;
        let guard = self.gate.lock().await;
        // An enable request may have been initializing the client.
        if let Some(api) = self.providers.get() {
            api.set_offline(true);
        }
        self.models.offline().await;
        guard
    }

    pub async fn run(
        &self,
        db: &Library,
        session: &str,
        revision: i64,
        action: &AccountAction,
    ) -> Result<Outcome, ()> {
        if matches!(action, AccountAction::Offline) {
            drop(self.drain().await);
            return Ok(Outcome::Offline);
        }
        if matches!(
            action,
            AccountAction::StartQuick { .. } | AccountAction::PauseQuick
        ) {
            let _controls = self.controls.lock().await;
            if let AccountAction::StartQuick { nodes } = action {
                if self.shutdown.is_cancelled()
                    || db.summary().await.map_err(|_| ())?.revision != revision
                {
                    return Ok(Outcome::Stale);
                }
                return Ok(if self.quick.start(session, *nodes).await {
                    Outcome::QuickStarted
                } else {
                    Outcome::SelectEngine
                });
            }
            self.quick.pause().await;
            return Ok(Outcome::QuickPaused);
        }
        self.network_action(db, revision, action).await
    }

    async fn network_action(
        &self,
        db: &Library,
        revision: i64,
        action: &AccountAction,
    ) -> Result<Outcome, ()> {
        let Some(_guard) = self.foreground().await else {
            return Ok(Outcome::Stale);
        };
        if self.shutdown.is_cancelled() {
            return Ok(Outcome::Interrupted);
        }
        match action {
            AccountAction::Offline
            | AccountAction::StartQuick { .. }
            | AccountAction::PauseQuick => unreachable!(),
            AccountAction::Schedule {
                site,
                username,
                minutes,
            } => Ok(
                match db
                    .schedule_sync(revision, (*site).into(), username, minutes.map(i64::from))
                    .await
                {
                    Ok(None) => Outcome::Stale,
                    Ok(Some(true)) => Outcome::Scheduled,
                    Ok(Some(false)) => Outcome::Unchanged,
                    Err(RefreshError::Storage) => Outcome::StorageFailure,
                    Err(_) => Outcome::InvalidSchedule,
                },
            ),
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
