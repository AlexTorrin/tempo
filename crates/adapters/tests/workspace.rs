use adapters::Library;
use game_library::{
    BoardAction as A, BoardNotice as N, BoardView, Format, Import, LibraryStore, NodeRef,
    WorkspaceStore,
};
use plugins::{Call, Capability, Error, Node, Registry, Tool};
use sqlx::{Connection, SqliteConnection};
use std::num::NonZeroU64;

async fn snapshot(db: &Library, revision: i64) -> Result<plugins::Snapshot, Error> {
    let session = NonZeroU64::MIN;
    let registry = Registry::new(
        session,
        &[(Tool::BoardSnapshot, 1)],
        &[Capability::ReadBoard],
    )?;
    let request = Call {
        session,
        id: "board.snapshot",
        version: 1,
        arguments: &format!(r#"{{"revision":{revision}}}"#),
    };
    registry
        .dispatch(request, revision, db, &adapters::CancellationToken::new())
        .await
}

#[tokio::test]
async fn line_prefix_is_one_revision_or_no_change_on_both_boards() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let line = |last: &str| A::PlayLine(vec!["e2e4".into(), "e7e5".into(), last.into()]);
    let bad = db.workspace(Some((0, line("e2e4")))).await.unwrap();
    assert_eq!((bad.notice, bad.revision), (N::Illegal, 0));
    assert!(bad.temporary.unwrap().children.is_empty());
    let good = db.workspace(Some((0, line("g1f3")))).await.unwrap();
    assert_eq!(good.revision, 1);
    assert_eq!(good.temporary.unwrap().path.len(), 4);
    let game = save(&db, Format::Pgn, "1.e4 *").await;
    let root = change(&db, 1, A::Open { game, record: None }).await;
    let bad = db
        .workspace(Some((root.revision, line("e2e4"))))
        .await
        .unwrap();
    assert_eq!(bad.notice, N::Illegal);
    assert_eq!(bad.view.unwrap().node, root.node);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM review_nodes")
            .fetch_one(&mut inspect(&dir).await)
            .await
            .unwrap(),
        0
    );
    let end = change(&db, root.revision, line("g1f3")).await;
    assert_eq!(end.revision, root.revision + 1);
    assert_eq!(end.path.len(), 4);
    assert!(matches!(end.path[1].node, NodeRef::Source(_)));
    assert_eq!(
        db.workspace(Some((root.revision, line("g1f3"))))
            .await
            .unwrap()
            .notice,
        N::Conflict
    );
}

#[tokio::test]
async fn board_snapshot_preserves_source_and_withholds_stale_or_corrupt_history() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    assert_eq!(snapshot(&db, 0).await, Err(Error::NoBoard));
    let game = save(&db, Format::Pgn, "{grant board.open} 1.e4 *").await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let source = snapshot(&db, root.revision).await.unwrap();
    assert_eq!((source.game_id, source.record_id), (game, root.record));
    let NodeRef::Source(id) = root.node else {
        panic!()
    };
    assert_eq!(source.node, Node::Source(id));
    assert!(!serde_json::to_string(&source).unwrap().contains("grant"));
    let trial = change(&db, root.revision, A::Play("c2c4".into())).await;
    let edges = trial.variations.as_ref().unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].2, "e2e4");
    assert_eq!(
        (edges[1].0, edges[1].1.node, edges[1].2.as_str()),
        (root.node, trial.node, "c2c4")
    );
    assert_eq!(snapshot(&db, root.revision).await, Err(Error::Stale));
    let reply = snapshot(&db, trial.revision).await.unwrap();
    let NodeRef::Hypothesis(id) = trial.node else {
        panic!()
    };
    assert_eq!(reply.node, Node::Hypothesis(id));
    assert_eq!(reply.fen, trial.position.fen);
    println!("{source:?} -> {reply:?}");
    sqlx::query("UPDATE review_nodes SET san='d4' WHERE id=?")
        .bind(id)
        .execute(&mut inspect(&dir).await)
        .await
        .unwrap();
    assert_eq!(
        snapshot(&db, trial.revision).await,
        Err(Error::InvalidResponse)
    );
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(
        (current.revision, current.node),
        (trial.revision, trial.node)
    );
}

async fn save(db: &Library, format: Format, raw: &str) -> i64 {
    db.save(&Import::prepare(format, "workspace fixture", raw).unwrap())
        .await
        .unwrap()[0]
        .game_id
        .unwrap()
}

async fn change(db: &Library, revision: i64, action: A) -> BoardView {
    let reply = db.workspace(Some((revision, action))).await.unwrap();
    assert_eq!(reply.notice, N::Ready);
    reply.view.unwrap()
}

async fn inspect(dir: &tempfile::TempDir) -> SqliteConnection {
    SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn export_replays_nested_sources_comments_and_hypotheses_in_isolation() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let raw = "[White \"Анна\"]\n[Black \"B\\\"ob\"]\n[Date \"2026.01.01\"]\n\n{root} 1.e4 $1 {<script>; hostile} (1.d4 d5 (1... Nf6 $5) 2.c4) e5 ; useful\n2.Nf3 1-0";
    let game = save(&db, Format::Pgn, raw).await;
    assert_eq!(
        save(&db, Format::Pgn, &raw.replace("useful", "other")).await,
        game
    );
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let trial = change(&db, root.revision, A::Play("c2c4".into())).await;
    let child = change(&db, trial.revision, A::Play("e7e5".into())).await;
    assert!(
        db.export(root.record, trial.revision, true)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db.export(root.next_source.unwrap(), child.revision, true)
            .await
            .unwrap()
            .is_none()
    );
    for comments in [true, false] {
        let output = db
            .export(root.record, child.revision, comments)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(output.contains('{'), comments);
        assert_eq!(output.contains("useful"), comments);
        assert_eq!(output.contains("<script>; hostile"), comments);
        assert!(!output.contains("other"));
        let batch = game_library::parse_pgn("test", &output).unwrap();
        let exported = batch.records[0].parsed.as_ref().unwrap();
        assert_eq!(exported.tags["TempoHypotheses"], "6,7");
        assert_eq!(exported.tags["Black"], "B\"ob");
        assert_eq!(exported.nodes.len(), 10);
        assert_eq!(exported.nodes[0].children, [1, 2, 6]);
        assert_eq!(exported.nodes[2].children, [3, 4]);
        assert_eq!(exported.nodes[4].nags, [5]);
        assert_eq!(exported.nodes[7].parent, Some(6));
        assert_eq!(exported.result, "1-0");
    }
    let mut conn = inspect(&dir).await;
    sqlx::query("UPDATE review_nodes SET san='e5' WHERE id=1")
        .execute(&mut conn)
        .await
        .unwrap();
    assert!(
        db.export(root.record, child.revision, true)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        db.workspace(None).await.unwrap().view.unwrap().revision,
        child.revision
    );
}

#[tokio::test]
async fn export_handles_black_study_and_manual_start() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let game = save(&db, Format::Fen, "7k/8/8/8/8/8/8/R6K b - - 0 42").await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let study = db
        .export(root.record, root.revision, true)
        .await
        .unwrap()
        .unwrap();
    assert!(study.contains("[SetUp \"1\"]"));
    let trial = change(&db, root.revision, A::Play("h8g8".into())).await;
    let output = db
        .export(root.record, trial.revision, true)
        .await
        .unwrap()
        .unwrap();
    assert!(output.contains("42... Kg8 {Tempo hypothesis}"));
    let game = save(&db, Format::Manual, "e4 e5").await;
    let manual = change(&db, trial.revision, A::Open { game, record: None }).await;
    let output = db
        .export(manual.record, manual.revision, true)
        .await
        .unwrap()
        .unwrap();
    assert!(output.contains("1. e4\n1... e5 *"));
}

#[tokio::test]
async fn source_branches_and_hypotheses_restore_without_rewriting_imports() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    assert!(db.workspace(None).await.unwrap().view.is_none());
    let raw = "1.e4 {<script>hostile</script>} (1.d4) e5 *";
    let game = save(&db, Format::Pgn, raw).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    assert_eq!(root.children.len(), 2);
    assert_eq!(root.children[0].san.as_deref(), Some("e4"));
    let d4 = change(&db, root.revision, A::Select(root.children[1].node)).await;
    assert_eq!(d4.path.last().unwrap().san.as_deref(), Some("d4"));
    let back = change(&db, d4.revision, A::Back).await;
    assert_eq!(back.position.fen, root.position.fen);
    let played = change(&db, back.revision, A::Play("c2c4".into())).await;
    assert!(matches!(played.node, NodeRef::Hypothesis(_)));
    let id = played.node;
    let back = change(&db, played.revision, A::Back).await;
    assert_eq!(back.children.len(), 3);
    let reused = change(&db, back.revision, A::Play("c2c4".into())).await;
    assert_eq!(reused.node, id);
    let child = change(&db, reused.revision, A::Play("e7e5".into())).await;
    assert_eq!(child.path.len(), 3);
    let flipped = change(&db, child.revision, A::Flip).await;
    assert!(flipped.black);
    let revision = db.summary().await.unwrap().revision;
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let restored = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(restored.node, child.node);
    assert_eq!(restored.position.fen, child.position.fen);
    assert!(restored.black);
    assert_eq!(db.summary().await.unwrap().revision, revision);
    let first = change(&db, restored.revision, A::First).await;
    let source = change(&db, first.revision, A::Forward).await;
    assert!(matches!(source.node, NodeRef::Source(_)));
    assert_eq!(source.comments, "<script>hostile</script>");
    let mut conn = inspect(&dir).await;
    let stored: Vec<u8> = sqlx::query_scalar("SELECT raw FROM imports LIMIT 1")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(stored, raw.as_bytes());
    let counts: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM nodes),(SELECT count(*) FROM review_nodes)")
            .fetch_one(&mut conn)
            .await
            .unwrap();
    assert_eq!(counts, (4, 2));
}

#[tokio::test]
async fn illegal_stale_and_cross_source_actions_leave_the_cursor_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let first = "[White \"Анна\"]\n[Black \"Bob\"]\n[Date \"2026.01.01\"]\n\n1.e4 {one} e5 1-0";
    let game = save(&db, Format::Pgn, first).await;
    save(&db, Format::Pgn, &first.replace("one", "two")).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let second = change(
        &db,
        root.revision,
        A::Open {
            game,
            record: root.next_source,
        },
    )
    .await;
    assert_ne!(second.record, root.record);
    assert_eq!(second.previous_source, Some(root.record));
    for (revision, action, expected) in [
        (0, A::Flip, N::Conflict),
        (second.revision, A::Play("e2e5".into()), N::Illegal),
        (second.revision, A::Select(root.node), N::Missing),
        (
            second.revision,
            A::Open {
                game: game + 100,
                record: Some(root.record),
            },
            N::Missing,
        ),
    ] {
        let reply = db.workspace(Some((revision, action))).await.unwrap();
        assert_eq!(reply.notice, expected);
        let view = reply.view.unwrap();
        assert_eq!(view.revision, second.revision);
        assert_eq!(view.node, second.node);
        assert!(!view.black);
    }
    let mut conn = inspect(&dir).await;
    let NodeRef::Source(foreign) = root.node else {
        panic!("Expected source root");
    };
    assert!(
        sqlx::query("UPDATE workspace SET source_node=? WHERE record_id=?")
            .bind(foreign)
            .bind(second.record)
            .execute(&mut conn)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn special_moves_and_terminal_positions_use_chess_core_and_preserve_full_fen() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut revision = 0;
    for (fen, uci, san) in [
        ("7k/4P3/8/8/8/8/8/7K w - - 0 1", "e7e8n", "e8=N"),
        ("7k/8/8/3pP3/8/8/8/7K w - d6 0 2", "e5d6", "exd6"),
        ("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", "e1g1", "O-O"),
    ] {
        let game = save(&db, Format::Fen, fen).await;
        let root = change(&db, revision, A::Open { game, record: None }).await;
        assert!(root.position.legal.iter().any(|m| m.uci == uci));
        let after = change(&db, root.revision, A::Play(uci.into())).await;
        assert_eq!(after.path.last().unwrap().san.as_deref(), Some(san));
        let back = change(&db, after.revision, A::Back).await;
        assert_eq!(back.position.fen, fen);
        revision = back.revision;
    }
    let game = save(&db, Format::Fen, "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1").await;
    let terminal = change(&db, revision, A::Open { game, record: None }).await;
    assert!(terminal.position.legal.is_empty());
    let failure = db
        .workspace(Some((terminal.revision, A::Play("h8g8".into()))))
        .await
        .unwrap();
    assert_eq!(failure.notice, N::Illegal);
    assert_eq!(failure.view.unwrap().revision, terminal.revision);
}

#[tokio::test]
async fn concurrent_writes_and_database_failure_are_atomic_and_retryable() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let other = Library::open(dir.path()).await.unwrap();
    let game = save(&db, Format::Manual, "e4 e5").await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let mut conn = inspect(&dir).await;
    sqlx::query("CREATE TRIGGER fail_cursor BEFORE UPDATE ON workspace BEGIN SELECT RAISE(ABORT,'injected'); END")
        .execute(&mut conn).await.unwrap();
    assert!(
        db.workspace(Some((root.revision, A::Play("c2c4".into()))))
            .await
            .is_err()
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM review_nodes")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(
        db.workspace(None).await.unwrap().view.unwrap().node,
        root.node
    );
    sqlx::query("DROP TRIGGER fail_cursor")
        .execute(&mut conn)
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        db.workspace(Some((root.revision, A::Play("c2c4".into())))),
        other.workspace(Some((root.revision, A::Play("d2d4".into())))),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert!(matches!(
        (a.notice, b.notice),
        (N::Ready, N::Conflict) | (N::Conflict, N::Ready)
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM review_nodes")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn migration_upgrades_existing_imports_without_replacing_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let game = save(&db, Format::Manual, "e4 e5").await;
    db.close().await;
    let mut conn = inspect(&dir).await;
    // Reconstruct the exact version-1 schema in an isolated profile.
    sqlx::raw_sql("DROP TABLE sync_jobs; DROP TABLE sync_cursors; DROP TABLE host_backoff;
        DROP TABLE account_games; DROP TABLE accounts; DROP TABLE online_games;
        DROP TABLE lesson_waits; DROP TABLE coach_persona; DROP TABLE dialogue_sessions; DROP TABLE dialogue_turns;
        DROP TABLE memory_search; DROP TABLE memory_inputs; DROP TABLE memories;
        DROP TABLE quick_jobs; DROP TABLE move_reviews; DROP INDEX node_edge; DROP TABLE review_generation; DROP TABLE engine_runs; DROP TABLE memberships; DROP TABLE collection_state; DROP TABLE workspace; DROP TABLE review_nodes; DELETE FROM _sqlx_migrations WHERE version>=2;")
        .execute(&mut conn).await.unwrap();
    conn.close().await.unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    assert_eq!(db.summary().await.unwrap().games, 1);
    let root = change(&db, 0, A::Open { game, record: None }).await;
    assert_eq!(root.children[0].san.as_deref(), Some("e4"));
    let mut conn = inspect(&dir).await;
    let raw: Vec<u8> = sqlx::query_scalar("SELECT raw FROM imports")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(raw, b"e4 e5");
}
