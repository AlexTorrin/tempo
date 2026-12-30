use super::{CancellationToken, Error, Library, Platform, Providers, Refresh, Result, http};
use crate::store::summary;
use scheduler::{Outcome, Recurring};
use sqlx::{query, query_as};

fn now() -> i64 {
    http::now().as_secs() as i64
}

impl Library {
    /// None disables future runs. The desktop drains active work before editing.
    pub async fn schedule_sync(
        &self,
        expected: i64,
        platform: Platform,
        username: &str,
        minutes: Option<i64>,
    ) -> Result<Option<bool>> {
        if minutes.is_some_and(|m| !(5..=1440).contains(&m)) {
            return Err(Error::Limit);
        }
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        if summary(&mut tx).await?.revision != expected {
            return Ok(None);
        }
        let account: i64 = sqlx::query_scalar(
            "SELECT id FROM accounts WHERE platform=? AND username=? AND connected=1",
        )
        .bind(platform.name())
        .bind(username)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::InvalidAccount)?;
        let change = match minutes {
            Some(minutes) => query(
                "INSERT INTO sync_jobs(account_id,minutes) VALUES(?,?)
                 ON CONFLICT(account_id) DO UPDATE SET minutes=excluded.minutes
                 WHERE minutes<>excluded.minutes",
            )
            .bind(account)
            .bind(minutes),
            None => query("DELETE FROM sync_jobs WHERE account_id=?").bind(account),
        };
        let changed = change.execute(&mut *tx).await?.rows_affected() != 0;
        if changed {
            query("UPDATE collection_state SET revision=revision+1")
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(Some(changed))
    }
}

impl Providers {
    /// At most one bounded batch per tick across this desktop's shared instance.
    pub async fn sync_tick(
        &self,
        db: &Library,
        cancel: &CancellationToken,
    ) -> Result<Option<Refresh>> {
        let Ok(_guard) = self.scheduled.try_lock() else {
            return Ok(None);
        };
        if self.offline() {
            return Err(Error::Offline);
        }
        let row: Option<(i64, i64, u8)> = query_as(
            "SELECT j.id,minutes,failures FROM sync_jobs j JOIN accounts a ON a.id=j.account_id
             WHERE connected=1 AND due<=? ORDER BY due,j.id LIMIT 1",
        )
        .bind(now())
        .fetch_optional(&db.0)
        .await?;
        let Some((id, minutes, failures)) = row else {
            return Ok(None);
        };
        let job = Recurring {
            id,
            interval_seconds: minutes * 60,
            failures,
        };
        let (next, result) = job
            .dispatch(
                async |key| {
                    let run = self.run_sync(db, key, cancel).await;
                    let outcome = match &run {
                        Ok(report) if report.more => Outcome::More,
                        Ok(_) => Outcome::Complete,
                        Err(Error::Offline | Error::Cancelled) => Outcome::Interrupted,
                        Err(Error::RetryAt(at)) => Outcome::RetryAt(*at as i64),
                        Err(_) => Outcome::Failed,
                    };
                    (outcome, run)
                },
                now,
            )
            .await;
        if let Some(deadline) = next {
            query("UPDATE sync_jobs SET due=?,failures=? WHERE id=?")
                .bind(deadline.due)
                .bind(deadline.failures)
                .bind(id)
                .execute(&db.0)
                .await?;
        }
        result.map(Some)
    }

    async fn run_sync(&self, db: &Library, id: i64, cancel: &CancellationToken) -> Result<Refresh> {
        let (site, username): (String, String) = query_as(
            "SELECT platform,username FROM accounts a JOIN sync_jobs j ON j.account_id=a.id
             WHERE j.id=? AND connected=1",
        )
        .bind(id)
        .fetch_optional(&db.0)
        .await?
        .ok_or(Error::InvalidAccount)?;
        let platform = match site.as_str() {
            "lichess" => Platform::Lichess,
            "chess.com" => Platform::ChessCom,
            _ => return Err(Error::InvalidAccount),
        };
        self.refresh(db, platform, &username, cancel).await
    }
}
