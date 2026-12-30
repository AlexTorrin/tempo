use crate::Library;
use analysis::Pass;
use engine::{CancellationToken, Error, Queue, Settings};
use sqlx::{query, query_as, query_scalar};
use std::time::SystemTime;

#[derive(sqlx::FromRow)]
struct Job {
    game_id: i64,
    record: i64,
    failures: u8,
    generation: i64,
}

impl Library {
    /// Includes deferred retries and the active game until its last checkpoint.
    pub async fn pending_quick(&self) -> Result<i64, sqlx::Error> {
        query_scalar("SELECT count(*) FROM quick_jobs")
            .fetch_one(&self.0)
            .await
    }

    /// Run one due game on the shared desktop queue. Return its source record ID.
    pub async fn quick_tick(
        &self,
        queue: &Queue,
        settings: Settings,
        nodes: u64,
        cancel: &CancellationToken,
    ) -> Result<Option<i64>, Error> {
        let Ok(_guard) = self.1.try_lock() else {
            return Ok(None);
        };
        let job: Option<Job> = query_as(
            "SELECT game_id,failures,generation,
                 (SELECT min(id) FROM records WHERE game_id=j.game_id) record
             FROM quick_jobs j CROSS JOIN review_generation
             WHERE due<=unixepoch() ORDER BY due,game_id LIMIT 1",
        )
        .fetch_optional(&self.0)
        .await
        .map_err(|_| Error::Storage)?;
        let Some(job) = job else { return Ok(None) };
        let result = self
            .review_pass(job.record, queue, Pass::Quick, settings, nodes, cancel)
            .await;
        let change = match result {
            Ok(_) => query(
                "DELETE FROM quick_jobs WHERE game_id=?
                 AND (SELECT generation FROM review_generation)=?",
            ),
            Err(error @ (Error::Cancelled | Error::Busy | Error::Limits | Error::Executable)) => {
                return Err(error);
            }
            Err(_) => {
                let now = SystemTime::UNIX_EPOCH
                    .elapsed()
                    .unwrap_or_default()
                    .as_secs();
                let retry = scheduler::retry(now as i64, job.failures);
                query(
                    "UPDATE quick_jobs SET failures=?,due=? WHERE game_id=?
                       AND (SELECT generation FROM review_generation)=?",
                )
                .bind(retry.failures)
                .bind(retry.due)
            }
        };
        let changed = change
            .bind(job.game_id)
            .bind(job.generation)
            .execute(&self.0)
            .await
            .map_err(|_| Error::Storage)?;
        if changed.rows_affected() != 1 {
            return Err(Error::Busy);
        }
        result.map(|_| Some(job.record))
    }
}
