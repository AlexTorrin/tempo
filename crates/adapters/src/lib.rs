//! Local persistence, online import and model adapters.
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use std::{path::Path, time::Duration};
mod accounts;
pub use accounts::Account;
mod backup;
mod browse;
mod cache;
mod export;
mod lm_studio;
pub use lm_studio::LmStudio;
mod memories;
mod online;
mod openai;
pub use openai::{ApiKey, CloudPreview, CloudReport, OpenAi, Purpose};
mod providers;
pub use providers::{CancellationToken, Providers, Refresh, RefreshError};
mod quick;
mod reviews;
pub use reviews::durable::{LessonHint, Wait};
pub use reviews::{Lesson, LessonFeedback, Ply, Report};
mod store;
mod temporary;
pub use temporary::TemporarySave;
mod tools;
pub use tools::Coach;
mod workspace;

pub struct Library(
    sqlx::SqlitePool,
    tokio::sync::Mutex<()>,
    tokio::sync::Mutex<temporary::Session>,
);

pub struct Summary {
    pub revision: i64,
    pub games: i64,
    pub studies: i64,
}

impl Library {
    /// Only the desktop composition root chooses the app-data directory.
    pub async fn open(app_data: &Path) -> Result<Self, sqlx::Error> {
        std::fs::create_dir_all(app_data)?;
        let options = SqliteConnectOptions::new()
            .filename(app_data.join("tempo.sqlite3"))
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(3));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        sqlx::migrate!().run(&pool).await?;
        Ok(Self(
            pool,
            tokio::sync::Mutex::new(()),
            tokio::sync::Mutex::new(temporary::Session::default()),
        ))
    }

    pub async fn close(self) {
        self.0.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::query_scalar;

    #[tokio::test]
    async fn every_connection_enforces_foreign_keys_wal_and_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path()).await.unwrap();
        let mut held = Vec::new();
        for _ in 0..4 {
            let mut connection = library.0.acquire().await.unwrap();
            let options: (i64, String, i64) = sqlx::query_as(
                "SELECT foreign_keys,journal_mode,timeout FROM pragma_foreign_keys,
                 pragma_journal_mode,pragma_busy_timeout",
            )
            .fetch_one(&mut *connection)
            .await
            .unwrap();
            assert_eq!(options, (1, "wal".into(), 3000));
            held.push(connection);
        }
    }

    #[tokio::test]
    async fn migration_drift_blocks_reopening_without_recreating_database() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path()).await.unwrap();
        let version: i64 = query_scalar("SELECT max(version) FROM _sqlx_migrations WHERE success")
            .fetch_one(&library.0)
            .await
            .unwrap();
        assert_eq!(version, 15);
        sqlx::query("UPDATE _sqlx_migrations SET checksum=x'00' WHERE version=1")
            .execute(&library.0)
            .await
            .unwrap();
        library.close().await;
        assert!(matches!(
            Library::open(dir.path()).await,
            Err(sqlx::Error::Migrate(_))
        ));
    }
}
