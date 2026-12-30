use crate::{Library, store, workspace};
use libsqlite3_sys as sqlite;
use sha2::{Digest, Sha256};
use sqlx::{
    Connection, Error, SqliteConnection as Db, query, query_scalar, sqlite::SqliteConnectOptions,
};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};
use tokio::task::spawn_blocking;

fn invalid() -> Error {
    Error::Protocol("Invalid or incompatible library snapshot".into())
}

fn valid(name: &str) -> bool {
    name.strip_suffix(".sqlite3")
        .and_then(|s| s.split_once('-'))
        .is_some_and(|(stamp, hash)| {
            stamp.len() == 13
                && stamp.bytes().all(|b| b.is_ascii_digit())
                && hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

fn digest(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32768];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        hash.update(&buffer[..n]);
    }
}

impl Library {
    fn directory(&self) -> Result<PathBuf, Error> {
        let directory = self
            .0
            .connect_options()
            .get_filename()
            .with_file_name("backups");
        fs::create_dir_all(&directory)?;
        if !directory.symlink_metadata()?.is_dir() {
            return Err(invalid());
        }
        Ok(directory)
    }

    pub fn backups(&self) -> Result<Vec<String>, Error> {
        let mut files = vec![];
        for entry in self.directory()?.read_dir()? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if valid(&name) && entry.file_type()?.is_file() {
                files.push(name);
            }
        }
        files.sort_unstable_by(|a, b| b.cmp(a));
        Ok(files)
    }

    pub async fn backup(&self) -> Result<String, Error> {
        let directory = self.directory()?;
        let file = tempfile::NamedTempFile::new_in(&directory)?;
        let mut source = self.0.acquire().await?;
        let mut target =
            Db::connect_with(&SqliteConnectOptions::new().filename(file.path())).await?;
        let runtime = tokio::runtime::Handle::current();
        spawn_blocking(move || {
            runtime.block_on(async move {
                {
                    let mut from = source.lock_handle().await?;
                    let mut to = target.lock_handle().await?;
                    // SAFETY: SQLx locks both distinct connections for the entire operation.
                    // No other destination access occurs between init and exactly one finish.
                    unsafe {
                        let job = sqlite::sqlite3_backup_init(
                            to.as_raw_handle().as_ptr(),
                            c"main".as_ptr(),
                            from.as_raw_handle().as_ptr(),
                            c"main".as_ptr(),
                        );
                        if job.is_null() {
                            return Err(invalid());
                        }
                        let step = sqlite::sqlite3_backup_step(job, -1);
                        let finish = sqlite::sqlite3_backup_finish(job);
                        if step != sqlite::SQLITE_DONE || finish != sqlite::SQLITE_OK {
                            return Err(invalid());
                        }
                    }
                }
                drop(source);
                // Publish one self-contained file, never a WAL or a partial snapshot.
                query("PRAGMA journal_mode=DELETE")
                    .execute(&mut target)
                    .await?;
                check(&mut target).await?;
                target.close().await?;
                file.as_file().sync_all()?;
                let stamp = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_err(|_| invalid())?
                    .as_millis();
                let name = format!("{stamp}-{}.sqlite3", digest(file.path())?);
                file.persist_noclobber(directory.join(&name))
                    .map_err(|e| e.error)?;
                Ok(name)
            })
        })
        .await
        .map_err(|_| invalid())?
    }

    /// False means another library or board write invalidated the confirmation.
    pub async fn restore(&self, name: &str, expected: i64, board: i64) -> Result<bool, Error> {
        if !valid(name) {
            return Err(invalid());
        }
        let source = self.directory()?.join(name);
        let hash = name[14..78].to_owned();
        let staged = spawn_blocking(move || {
            if !source.symlink_metadata()?.is_file() {
                return Err(invalid());
            }
            let mut file = tempfile::NamedTempFile::new()?;
            io::copy(&mut fs::File::open(source)?, &mut file)?;
            if digest(file.path())? != hash {
                return Err(invalid());
            }
            Ok(file)
        })
        .await
        .map_err(|_| invalid())??;
        // A dedicated connection cannot leak an attachment back into the pool.
        let mut db = Db::connect_with(&self.0.connect_options()).await?;
        query("PRAGMA trusted_schema=OFF").execute(&mut db).await?;
        query("ATTACH DATABASE ? AS snapshot")
            .bind(staged.path().to_str().ok_or_else(invalid)?)
            .execute(&mut db)
            .await?;
        verify(&mut db).await?;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        let current: i64 = query_scalar("SELECT revision FROM main.workspace")
            .fetch_one(&mut *tx)
            .await?;
        if current != board || store::summary(&mut tx).await?.revision != expected {
            tx.rollback().await?;
            return Ok(false);
        }
        replace(&mut tx, expected, board).await?;
        tx.commit().await?;
        Ok(true)
    }
}

async fn check(db: &mut Db) -> Result<(), Error> {
    if query_scalar::<_, String>("PRAGMA integrity_check")
        .fetch_one(&mut *db)
        .await?
        != "ok"
        || query("PRAGMA foreign_key_check")
            .fetch_optional(db)
            .await?
            .is_some()
    {
        return Err(invalid());
    }
    Ok(())
}

async fn verify(db: &mut Db) -> Result<(), Error> {
    let compatible: bool = query_scalar(
        "WITH a AS (SELECT type,name,sql FROM main.sqlite_schema),
              b AS (SELECT type,name,sql FROM snapshot.sqlite_schema),
              c AS (SELECT version,checksum,success FROM main._sqlx_migrations),
              d AS (SELECT version,checksum,success FROM snapshot._sqlx_migrations)
         SELECT NOT EXISTS(SELECT * FROM a EXCEPT SELECT * FROM b)
            AND NOT EXISTS(SELECT * FROM b EXCEPT SELECT * FROM a)
            AND NOT EXISTS(SELECT * FROM c EXCEPT SELECT * FROM d)
            AND NOT EXISTS(SELECT * FROM d EXCEPT SELECT * FROM c)
            AND (SELECT count(*) FROM snapshot.workspace)=1
            AND (SELECT count(*) FROM snapshot.collection_state)=1
            AND (SELECT count(*) FROM snapshot.coach_persona)=1
            AND NOT EXISTS(SELECT 1 FROM snapshot.memories m WHERE (m.kind='summary')
                <> EXISTS(SELECT 1 FROM snapshot.memory_inputs i WHERE i.summary=m.id))
            AND NOT EXISTS(SELECT 1 FROM snapshot.records
                           WHERE tags IS NOT NULL AND NOT json_valid(tags))
            AND NOT EXISTS(SELECT 1 FROM snapshot.nodes WHERE NOT json_valid(comments))",
    )
    .fetch_one(&mut *db)
    .await?;
    if !compatible
        || query_scalar::<_, String>("PRAGMA snapshot.integrity_check")
            .fetch_one(&mut *db)
            .await?
            != "ok"
        || query("PRAGMA snapshot.foreign_key_check")
            .fetch_optional(db)
            .await?
            .is_some()
    {
        return Err(invalid());
    }
    Ok(())
}

async fn replace(db: &mut Db, expected: i64, board: i64) -> Result<(), Error> {
    // Keep the live schema. Only a full restore may replace immutable imports.
    sqlx::raw_sql(
        "UPDATE main.review_generation SET generation=generation+1;
         DELETE FROM main.lesson_waits;
         DELETE FROM main.move_reviews;
         DELETE FROM main.quick_jobs;
         DELETE FROM main.engine_runs;
         INSERT INTO main.engine_runs SELECT * FROM snapshot.engine_runs;
         DELETE FROM main.workspace;
         DELETE FROM main.coach_persona;
         INSERT INTO main.coach_persona SELECT * FROM snapshot.coach_persona;
         DELETE FROM main.dialogue_sessions;
         DELETE FROM main.dialogue_turns;
         DELETE FROM main.memberships;
         DELETE FROM main.account_games;
         DELETE FROM main.sync_cursors;
         DELETE FROM main.sync_jobs;
         DELETE FROM main.accounts;
         DELETE FROM main.online_games;
         DELETE FROM main.review_nodes;
         DELETE FROM main.memory_search;
         DELETE FROM main.memories;
         DELETE FROM main.nodes;
         DELETE FROM main.positions;
         DELETE FROM main.records;
         DELETE FROM main.games;
         DROP TRIGGER main.retain_import;
         DELETE FROM main.imports;
         CREATE TRIGGER retain_import BEFORE DELETE ON imports
BEGIN SELECT RAISE(ABORT, 'immutable import'); END;
         INSERT INTO main.imports SELECT * FROM snapshot.imports;
         INSERT INTO main.games SELECT * FROM snapshot.games;
         INSERT INTO main.quick_jobs SELECT * FROM snapshot.quick_jobs;
         INSERT INTO main.accounts SELECT * FROM snapshot.accounts;
         INSERT INTO main.sync_cursors SELECT * FROM snapshot.sync_cursors;
         INSERT INTO main.sync_jobs SELECT * FROM snapshot.sync_jobs;
         INSERT INTO main.host_backoff SELECT * FROM snapshot.host_backoff WHERE true
            ON CONFLICT(platform) DO UPDATE SET retry_at=max(retry_at,excluded.retry_at);
         INSERT INTO main.online_games SELECT * FROM snapshot.online_games;
         INSERT INTO main.account_games SELECT * FROM snapshot.account_games;
         INSERT INTO main.records SELECT * FROM snapshot.records;
         INSERT INTO main.positions SELECT * FROM snapshot.positions;
         INSERT INTO main.nodes SELECT * FROM snapshot.nodes;
         INSERT INTO main.memories SELECT * FROM snapshot.memories;
         INSERT INTO main.memory_inputs SELECT * FROM snapshot.memory_inputs;
         INSERT INTO main.memory_search(rowid,body) SELECT id,body FROM main.memories;
         INSERT INTO main.move_reviews SELECT * FROM snapshot.move_reviews;
         INSERT INTO main.review_nodes SELECT * FROM snapshot.review_nodes;
         INSERT INTO main.dialogue_turns SELECT * FROM snapshot.dialogue_turns ORDER BY id;
         INSERT INTO main.dialogue_sessions SELECT * FROM snapshot.dialogue_sessions ORDER BY id;
         INSERT INTO main.lesson_waits SELECT * FROM snapshot.lesson_waits;
         INSERT INTO main.memberships SELECT * FROM snapshot.memberships;
         INSERT INTO main.workspace SELECT * FROM snapshot.workspace;",
    )
    .execute(&mut *db)
    .await?;
    query("UPDATE main.collection_state SET revision=max(?, (SELECT revision FROM snapshot.collection_state))+1")
        .bind(expected).execute(&mut *db).await?;
    query("UPDATE main.workspace SET revision=max(?,revision)+1")
        .bind(board)
        .execute(&mut *db)
        .await?;
    store::summary(db).await?;
    crate::memories::persona(db).await?;
    workspace::validate_cursor(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_library::{BoardAction, Format, Import, LibraryStore, WorkspaceStore};

    async fn save(db: &Library, raw: &str) {
        db.save(&Import::prepare(Format::Pgn, "fixture", raw).unwrap())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn live_snapshot_round_trip_invalidates_both_revisions() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        let peer = Library::open(dir.path()).await.unwrap();
        let empty = db.backup().await.unwrap();
        let raw = "1.e4 {note} (1.d4) e5 *";
        save(&db, raw).await;
        db.workspace(Some((
            0,
            BoardAction::Open {
                game: 1,
                record: None,
            },
        )))
        .await
        .unwrap();
        let name = db.backup().await.unwrap();
        save(&peer, "1.c4 *").await;
        assert!(!db.restore(&name, 1, 1).await.unwrap());
        assert!(!db.restore(&name, 2, 0).await.unwrap());
        assert_eq!(peer.summary().await.unwrap().games, 2);
        assert!(db.restore(&name, 2, 1).await.unwrap());
        let result = peer.summary().await.unwrap();
        assert_eq!(result.games, 1);
        assert!(result.revision > 2);
        let bytes: Vec<u8> = query_scalar("SELECT raw FROM imports")
            .fetch_one(&peer.0)
            .await
            .unwrap();
        assert_eq!(bytes, raw.as_bytes());
        assert!(query("DELETE FROM imports").execute(&peer.0).await.is_err());
        assert!(db.restore(&empty, result.revision, 2).await.unwrap());
        assert_eq!(peer.summary().await.unwrap().games, 0);
        assert_eq!(peer.workspace(None).await.unwrap().revision, 3);
        assert_eq!(db.backups().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn standalone_backup_restores_into_a_fresh_profile() {
        let original = tempfile::tempdir().unwrap();
        let fresh = tempfile::tempdir().unwrap();
        let source = Library::open(original.path()).await.unwrap();
        save(&source, "1.e4 (1.d4) e5 *").await;
        let name = source.backup().await.unwrap();
        let target = Library::open(fresh.path()).await.unwrap();
        fs::copy(
            source.directory().unwrap().join(&name),
            target.directory().unwrap().join(&name),
        )
        .unwrap();
        assert!(target.restore(&name, 0, 0).await.unwrap());
        target.close().await;
        let reopened = Library::open(fresh.path()).await.unwrap();
        assert_eq!(reopened.summary().await.unwrap().games, 1);
        let branches: Vec<String> =
            query_scalar("SELECT san FROM nodes WHERE ply=1 ORDER BY branch")
                .fetch_all(&reopened.0)
                .await
                .unwrap();
        assert_eq!(branches, ["e4", "d4"]);
        assert_eq!(source.summary().await.unwrap().revision, 1);
    }

    #[tokio::test]
    async fn corrupt_missing_and_foreign_paths_leave_live_database_writable() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        let name = db.backup().await.unwrap();
        let file = db.directory().unwrap().join(&name);
        save(&db, "1.d4 *").await;
        fs::write(&file, b"broken").unwrap();
        assert!(db.restore(&name, 1, 0).await.is_err());
        fs::remove_file(&file).unwrap();
        assert!(db.restore(&name, 1, 0).await.is_err());
        assert!(db.restore("../tempo.sqlite3", 1, 0).await.is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("tempo.sqlite3"), file).unwrap();
            assert!(db.restore(&name, 1, 0).await.is_err());
            assert!(db.backups().unwrap().is_empty());
        }
        save(&db, "1.e4 *").await;
        assert_eq!(db.summary().await.unwrap().games, 2);
    }

    #[tokio::test]
    async fn rejects_matching_hash_with_incompatible_schema_history_or_broken_links() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        save(&db, "1.d4 *").await;
        let directory = db.directory().unwrap();
        for change in [
            "UPDATE _sqlx_migrations SET checksum=x'01'",
            "DROP INDEX imports_digest",
            "UPDATE records SET tags='broken'",
            "UPDATE nodes SET comments='broken'",
            "INSERT INTO memberships(name,game_id) VALUES('bad',99)",
            "UPDATE workspace SET revision=9223372036854775807",
            "DELETE FROM coach_persona",
        ] {
            let path = directory.join(db.backup().await.unwrap());
            let mut other = Db::connect_with(
                &SqliteConnectOptions::new()
                    .foreign_keys(false)
                    .filename(&path),
            )
            .await
            .unwrap();
            query(change).execute(&mut other).await.unwrap();
            other.close().await.unwrap();
            let name = format!("1700000000000-{}.sqlite3", digest(&path).unwrap());
            fs::rename(path, directory.join(&name)).unwrap();
            assert!(db.restore(&name, 1, 0).await.is_err(), "{change}");
            assert_eq!(db.summary().await.unwrap().revision, 1);
            assert_eq!(db.workspace(None).await.unwrap().revision, 0);
        }
    }
}
