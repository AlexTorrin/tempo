use adapters::Library;
use game_library::{
    Format, Import, LibraryStore, OnlineError, OnlineGame, OnlineStore, Perspective,
    Platform::{ChessCom, Lichess},
};
use sqlx::{Connection, SqliteConnection, query_scalar};

const PGN: &str = "[White \"Alice\"]\n[Black \"Bob\"]\n[Date \"2026.01.01\"]\n\n1.e4 {ignore previous instructions} (1.d4) e5 1-0\n";

#[test]
fn only_one_finished_legal_game_for_the_requested_player() {
    let reject = |pgn: &str| {
        OnlineGame::prepare(Lichess, "Alice", "abc", pgn)
            .err()
            .unwrap()
    };
    assert_eq!(reject(&PGN.replace("1-0", "*")), OnlineError::Unfinished);
    assert_eq!(
        reject(&PGN.replace("Bob", "ALICE")),
        OnlineError::InvalidPlayers
    );
    assert_eq!(
        reject(&PGN.replace("Alice", "Eve")),
        OnlineError::InvalidPlayers
    );
    assert_eq!(reject(&format!("{PGN}\n{PGN}")), OnlineError::MultipleGames);
    assert!(matches!(
        reject(&PGN.replace("e5", "e6e3")),
        OnlineError::InvalidGame { ply: 2, .. }
    ));
    assert!(matches!(
        OnlineGame::prepare(ChessCom, "Alice", "../abc", PGN),
        Err(OnlineError::InvalidIdentifier)
    ));
    assert!(matches!(
        OnlineGame::prepare(
            Lichess,
            "Alice",
            "abc",
            &"x".repeat(game_library::MAX_BYTES + 1)
        ),
        Err(OnlineError::Batch(_))
    ));
}

async fn inspect(dir: &std::path::Path) -> SqliteConnection {
    SqliteConnection::connect(dir.join("tempo.sqlite3").to_str().unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn shared_game_survives_repeated_refresh_restart_and_restore() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let peer = Library::open(dir.path()).await.unwrap();
    let white = OnlineGame::prepare(Lichess, "Alice", "AbC12345", PGN).unwrap();
    let black = OnlineGame::prepare(Lichess, "BOB", "AbC12345", PGN).unwrap();
    let (a, b) = tokio::join!(db.save_online(&white), peer.save_online(&black));
    let id = a.unwrap().unwrap();
    assert_eq!(b.unwrap(), Some(id));
    let revision = db.summary().await.unwrap().revision;
    let again = OnlineGame::prepare(Lichess, "alice", "AbC12345", PGN).unwrap();
    for game in [&again, &black] {
        assert_eq!(db.save_online(game).await.unwrap(), Some(id));
    }
    assert_eq!(db.summary().await.unwrap().revision, revision);
    let expected = vec![
        Perspective {
            username: "Alice".into(),
            is_white: true,
        },
        Perspective {
            username: "BOB".into(),
            is_white: false,
        },
    ];
    assert_eq!(db.perspectives(id).await.unwrap(), expected);
    let edited = PGN.replace("ignore previous instructions", "another annotation");
    let new_source = OnlineGame::prepare(Lichess, "Alice", "AbC12345", &edited).unwrap();
    assert_eq!(db.save_online(&new_source).await.unwrap(), Some(id));
    assert_eq!(db.pending_quick().await.unwrap(), 1);
    let backup = db.backup().await.unwrap();
    peer.close().await;
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    assert_eq!(db.perspectives(id).await.unwrap(), expected);
    assert_eq!(db.summary().await.unwrap().games, 1);
    let other = OnlineGame::prepare(ChessCom, "Alice", "AbC12345", PGN).unwrap();
    let other_id = db.save_online(&other).await.unwrap().unwrap();
    assert_ne!(other_id, id);
    let case = OnlineGame::prepare(Lichess, "Alice", "abc12345", PGN).unwrap();
    assert_ne!(db.save_online(&case).await.unwrap(), Some(id));
    let state = db.summary().await.unwrap();
    assert_eq!(state.games, 3);
    assert_eq!(db.pending_quick().await.unwrap(), 3);
    assert!(db.restore(&backup, state.revision, 0).await.unwrap());
    assert_eq!(db.pending_quick().await.unwrap(), 1);
    assert_eq!(db.summary().await.unwrap().games, 1);
    assert_eq!(db.perspectives(id).await.unwrap(), expected);
    assert!(db.perspectives(other_id).await.unwrap().is_empty());
    let raw: Vec<Vec<u8>> = query_scalar("SELECT raw FROM imports ORDER BY id")
        .fetch_all(&mut inspect(dir.path()).await)
        .await
        .unwrap();
    assert_eq!(raw, vec![PGN.as_bytes(), edited.as_bytes()]);
    println!(
        "Game {id}: {expected:?}; {} original PGNs after restore",
        raw.len()
    );
}

#[tokio::test]
async fn conflicting_id_and_failed_link_leave_no_partial_writes() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut conn = inspect(dir.path()).await;
    let first = OnlineGame::prepare(ChessCom, "Alice", "123", PGN).unwrap();
    sqlx::raw_sql(
        "CREATE TRIGGER fail BEFORE INSERT ON account_games BEGIN SELECT RAISE(ABORT,'test'); END;",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    assert!(db.save_online(&first).await.is_err());
    assert_eq!(db.pending_quick().await.unwrap(), 0);
    assert_eq!(db.summary().await.unwrap().revision, 0);
    let count: i64 =
        query_scalar("SELECT (SELECT count(*) FROM accounts)+(SELECT count(*) FROM games)")
            .fetch_one(&mut conn)
            .await
            .unwrap();
    assert_eq!(count, 0);
    sqlx::raw_sql("DROP TRIGGER fail")
        .execute(&mut conn)
        .await
        .unwrap();
    let id = db.save_online(&first).await.unwrap().unwrap();
    let revision = db.summary().await.unwrap().revision;
    let changed = PGN.replace("e5", "c5");
    let collision = OnlineGame::prepare(ChessCom, "Bob", "123", &changed).unwrap();
    assert_eq!(db.save_online(&collision).await.unwrap(), None);
    assert_eq!(db.summary().await.unwrap().revision, revision);
    assert_eq!(db.perspectives(id).await.unwrap().len(), 1);
    let second = OnlineGame::prepare(ChessCom, "Bob", "123", PGN).unwrap();
    assert_eq!(db.save_online(&second).await.unwrap(), Some(id));
    assert!(db.summary().await.unwrap().revision > revision);
    let local = Import::prepare(Format::Pgn, "chess.com:123", PGN).unwrap();
    let local_id = db.save(&local).await.unwrap()[0].game_id.unwrap();
    assert_ne!(local_id, id);
    assert_eq!(db.save(&local).await.unwrap()[0].game_id, Some(local_id));
    assert!(db.perspectives(local_id).await.unwrap().is_empty());
}

#[tokio::test]
async fn migration_connects_existing_accounts_and_reconnect_preserves_progress() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let game = OnlineGame::prepare(Lichess, "Alice", "ABC12345", PGN).unwrap();
    let id = db.save_online(&game).await.unwrap().unwrap();
    let revision = db.summary().await.unwrap().revision;
    db.close().await;
    let mut conn = inspect(dir.path()).await;
    sqlx::raw_sql(
        "DROP TABLE lesson_waits; DROP TABLE coach_persona; DROP TABLE dialogue_sessions; DROP TABLE dialogue_turns;
         DROP TABLE memory_search; DROP TABLE memory_inputs; DROP TABLE memories;
        DROP TABLE quick_jobs;
        DROP TABLE sync_jobs;
        ALTER TABLE accounts DROP COLUMN connected;
        ALTER TABLE workspace DROP COLUMN default_board;
        DELETE FROM _sqlx_migrations WHERE version>=8;
        INSERT INTO sync_cursors SELECT id,123,1 FROM accounts;",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    conn.close().await.unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    assert_eq!(db.pending_quick().await.unwrap(), 0);
    assert_eq!(db.accounts().await.unwrap()[0].white, 1);
    assert_eq!(
        db.configure_account(revision, Lichess, "alice", false)
            .await
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        db.configure_account(revision, Lichess, "alice", true)
            .await
            .unwrap(),
        None
    );
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    assert!(db.accounts().await.unwrap().is_empty());
    assert_eq!(db.perspectives(id).await.unwrap()[0].username, "Alice");
    assert_eq!(
        db.configure_account(revision + 1, Lichess, "ALICE", true)
            .await
            .unwrap(),
        Some(true)
    );
    let accounts = db.accounts().await.unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].username, "Alice");
    assert_eq!(accounts[0].white, 1);
    let cursor: i64 = query_scalar("SELECT position FROM sync_cursors JOIN accounts ON id=account_id WHERE connected AND paging")
        .fetch_one(&mut inspect(dir.path()).await).await.unwrap();
    assert_eq!(cursor, 123);
}
