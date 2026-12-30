use crate::Library;
use engine::{Cache, Completed, Error};
use sha2::{Digest, Sha256};

struct RunCache(sqlx::SqlitePool);

impl Library {
    pub fn engine_cache(&self) -> impl Cache + use<> {
        RunCache(self.0.clone())
    }
}

pub(crate) fn checksum(key: &str, value: &str) -> Vec<u8> {
    Sha256::new()
        .chain_update(key)
        .chain_update([0])
        .chain_update(value)
        .finalize()
        .to_vec()
}

pub(crate) async fn checked_row(
    db: &mut sqlx::SqliteConnection,
    id: i64,
) -> Result<(i64, String, String), Error> {
    let (key, value, digest): (String, String, Vec<u8>) =
        sqlx::query_as("SELECT compatibility,evidence,checksum FROM engine_runs WHERE id=?")
            .bind(id)
            .fetch_one(db)
            .await
            .map_err(|_| Error::Storage)?;
    if checksum(&key, &value) != digest {
        return Err(Error::Storage);
    }
    Ok((id, key, value))
}

impl Cache for RunCache {
    async fn latest(&self, key: &str) -> Result<Option<(i64, String)>, Error> {
        let row: Option<(i64, String, Vec<u8>)> = sqlx::query_as(
            "SELECT id,evidence,checksum FROM engine_runs WHERE compatibility=? ORDER BY id DESC LIMIT 1"
        ).bind(key).fetch_optional(&self.0).await.map_err(|_| Error::Storage)?;
        Ok(row.and_then(|(id, value, digest)| {
            (checksum(key, &value) == digest).then_some((id, value))
        }))
    }

    async fn append(&self, completed: Completed) -> Result<i64, Error> {
        let (key, value) = completed.fields();
        sqlx::query_scalar(
            "INSERT INTO engine_runs(compatibility,evidence,checksum) VALUES(?,?,?) RETURNING id",
        )
        .bind(key)
        .bind(value)
        .bind(checksum(key, value))
        .fetch_one(&self.0)
        .await
        .map_err(|_| Error::Storage)
    }
}
