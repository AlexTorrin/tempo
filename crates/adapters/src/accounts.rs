use crate::{Library, store::summary};
use game_library::Platform;
use sqlx::{Error, query, query_as};

pub struct Account {
    pub id: i64,
    pub platform: Platform,
    pub username: String,
    pub white: i64,
    pub black: i64,
    pub sync_minutes: Option<i64>,
}

impl Library {
    pub async fn accounts(&self) -> Result<Vec<Account>, Error> {
        let rows: Vec<(i64, String, String, i64, i64, Option<i64>)> = query_as(
            "SELECT a.id,a.platform,a.username,count(*) FILTER(WHERE is_white=1),
             count(*) FILTER(WHERE is_white=0),j.minutes FROM accounts a
             LEFT JOIN sync_jobs j ON j.account_id=a.id
             LEFT JOIN account_games g ON g.account_id=a.id WHERE connected=1
             GROUP BY a.id ORDER BY a.platform,a.username",
        )
        .fetch_all(&self.0)
        .await?;
        rows.into_iter()
            .map(|(id, site, username, white, black, sync_minutes)| {
                let platform = match site.as_str() {
                    "lichess" => Platform::Lichess,
                    "chess.com" => Platform::ChessCom,
                    _ => return Err(Error::Protocol("unknown platform".into())),
                };
                Ok(Account {
                    id,
                    platform,
                    username,
                    white,
                    black,
                    sync_minutes,
                })
            })
            .collect()
    }

    /// Disconnecting retains provenance and checkpoints. None means stale revision.
    pub async fn configure_account(
        &self,
        expected: i64,
        platform: Platform,
        username: &str,
        connected: bool,
    ) -> Result<Option<bool>, Error> {
        if !platform.valid_username(username) {
            return Err(Error::InvalidArgument("invalid username".into()));
        }
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        if summary(&mut tx).await?.revision != expected {
            return Ok(None);
        }
        let sql = if connected {
            "INSERT INTO accounts(platform,username) VALUES(?,?) ON CONFLICT(platform,username)
             DO UPDATE SET connected=1 WHERE connected=0"
        } else {
            "UPDATE accounts SET connected=0 WHERE platform=? AND username=? AND connected=1"
        };
        let changed = query(sql)
            .bind(platform.name())
            .bind(username)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            != 0;
        if changed {
            if !connected {
                query("DELETE FROM sync_jobs WHERE account_id IN (SELECT id FROM accounts WHERE connected=0)")
                    .execute(&mut *tx).await?;
            }
            query("UPDATE collection_state SET revision=revision+1")
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(Some(changed))
    }
}
