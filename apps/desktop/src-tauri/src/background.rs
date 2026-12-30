use crate::analysis::Service;
use adapters::{CancellationToken, Library};
use engine::{Error, Queue, Settings};
use serde::Serialize;
use std::time::Duration;
use tauri::Manager;
use tokio::sync::{Mutex, OnceCell};
use ts_rs::TS;

#[derive(Default)]
struct Config {
    installed: Option<(String, Queue)>,
    enabled: Option<(u32, CancellationToken)>,
}

#[derive(Default)]
pub struct Quick {
    config: Mutex<Config>,
    // Held through the adapter's last checkpoint, independently of selection.
    running: Mutex<bool>,
}

#[derive(Serialize, TS)]
pub struct Progress {
    pending: String,
    nodes: Option<u32>,
    running: bool,
    failed: bool,
    pub syncing: bool,
    pub sync_failed: bool,
}

impl Quick {
    async fn stop(&self, config: &mut Config) {
        if let Some((_, token)) = config.enabled.take() {
            token.cancel();
        }
        *self.running.lock().await = false;
    }

    pub async fn install(&self, session: String, queue: Queue) {
        let mut config = self.config.lock().await;
        self.stop(&mut config).await;
        config.installed = Some((session, queue));
    }

    pub async fn pause(&self) {
        self.stop(&mut *self.config.lock().await).await;
    }

    pub async fn start(&self, session: &str, nodes: u32) -> bool {
        let mut config = self.config.lock().await;
        if !matches!(&config.installed, Some((owner, _)) if owner == session)
            || !(1..=100_000_000).contains(&nodes)
        {
            return false;
        }
        self.stop(&mut config).await;
        config.enabled = Some((nodes, CancellationToken::new()));
        true
    }

    pub async fn progress(&self, db: &Library) -> Result<Progress, ()> {
        let pending = db.pending_quick().await.map_err(|_| ())?.to_string();
        let config = self.config.lock().await;
        let status = self.running.try_lock();
        Ok(Progress {
            nodes: config.enabled.as_ref().map(|(nodes, _)| *nodes),
            pending,
            running: status.is_err(),
            failed: status.is_ok_and(|failed| *failed),
            syncing: false,
            sync_failed: false,
        })
    }

    pub async fn tick(&self, db: &Library) {
        let config = self.config.lock().await;
        let Some((nodes, cancel)) = config.enabled.clone() else {
            return;
        };
        let Some((_, queue)) = config.installed.clone() else {
            return;
        };
        let Ok(mut failed) = self.running.try_lock() else {
            return;
        };
        drop(config);
        match db
            .quick_tick(&queue, Settings::default(), nodes.into(), &cancel)
            .await
        {
            Ok(None) | Err(Error::Cancelled | Error::Busy) => (),
            Ok(Some(_)) => *failed = false,
            Err(_) => *failed = true,
        }
    }
}

pub fn launch(app: &tauri::AppHandle) {
    for network in [true, false] {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let service = app.state::<Service>();
            let cell = app.state::<OnceCell<Library>>();
            loop {
                tokio::select! {
                    () = service.accounts.shutdown.cancelled() => break,
                    () = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
                if let Some(db) = cell.get() {
                    if network {
                        service.accounts.tick(db).await;
                    } else {
                        service.accounts.quick.tick(db).await;
                    }
                }
            }
        });
    }
}
