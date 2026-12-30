use adapters::{Library, TemporarySave};
use game_library::{
    BoardAction, Decision, Format, Import, LibraryStore, TemporaryAction as A, TemporaryBoard,
    TemporaryError as E, WorkspaceStore, parse_pgn,
};
use sqlx::{Connection, SqliteConnection, query, query_scalar};

fn act(board: &mut TemporaryBoard, action: A) {
    board.apply(board.revision(), action).unwrap();
}

fn tree() -> TemporaryBoard {
    let mut board = TemporaryBoard::default();
    for action in [
        A::Play("e2e4".into()),
        A::Play("e7e5".into()),
        A::Back,
        A::Play("c7c5".into()),
        A::First,
        A::Play("d2d4".into()),
        A::Flip,
    ] {
        act(&mut board, action);
    }
    board
}

async fn inspect(dir: &tempfile::TempDir) -> SqliteConnection {
    SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap()
}

async fn counts(db: &mut SqliteConnection) -> (i64, i64, i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM imports),(SELECT count(*) FROM games),
         (SELECT count(*) FROM records),(SELECT count(*) FROM nodes),
         (SELECT count(*) FROM positions),(SELECT count(*) FROM quick_jobs)",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

#[tokio::test]
async fn moves_and_restart_do_not_write_until_explicit_save() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let board = tree();
    let mut conn = inspect(&dir).await;
    assert_eq!(counts(&mut conn).await, (0, 0, 0, 0, 0, 0));
    assert_eq!(db.summary().await.unwrap().revision, 0);
    assert!(db.workspace(None).await.unwrap().view.is_none());
    db.close().await;
    drop(board);
    let db = Library::open(dir.path()).await.unwrap();
    let board = TemporaryBoard::default();
    assert_eq!(board.pgn(0), Err(E::Empty));
    assert_eq!(counts(&mut conn).await, (0, 0, 0, 0, 0, 0));

    let board = tree();
    let before = format!("{:?}", board.view());
    let TemporarySave::Saved { summary, saved } = db
        .save_temporary(&board, board.revision(), 0)
        .await
        .unwrap()
    else {
        panic!("expected explicit save")
    };
    assert_eq!(summary.games, 1);
    assert_eq!(summary.studies, 0);
    assert_eq!(saved.decision, Decision::Created);
    assert_eq!(format!("{:?}", board.view()), before);
    assert!(db.workspace(None).await.unwrap().view.is_none());
    assert_eq!(counts(&mut conn).await, (1, 1, 1, 5, 5, 1));
    let raw: Vec<u8> = query_scalar("SELECT raw FROM imports")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(
        String::from_utf8(raw).unwrap(),
        board.pgn(board.revision()).unwrap()
    );

    // A lost save response cannot duplicate the import, even across pools.
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let TemporarySave::Conflict { summary } = db
        .save_temporary(&board, board.revision(), 0)
        .await
        .unwrap()
    else {
        panic!("expected stale library guard")
    };
    let TemporarySave::Saved { saved: retry, .. } = db
        .save_temporary(&board, board.revision(), summary.revision)
        .await
        .unwrap()
    else {
        panic!("expected idempotent retry")
    };
    assert_eq!(retry.import_id, saved.import_id);
    assert_eq!(retry.game_id, saved.game_id);
    assert_eq!(retry.decision, Decision::Duplicate);
    assert_eq!(counts(&mut conn).await, (1, 1, 1, 5, 5, 1));

    let opened = db
        .workspace(Some((
            0,
            BoardAction::Open {
                game: saved.game_id.unwrap(),
                record: None,
            },
        )))
        .await
        .unwrap()
        .view
        .unwrap();
    let exported = db
        .export(opened.record, opened.revision, true)
        .await
        .unwrap()
        .unwrap();
    let batch = parse_pgn("saved tree", &exported).unwrap();
    let game = batch.records[0].parsed.as_ref().unwrap();
    assert_eq!(game.nodes.len(), 5);
    let root = &game.nodes[0];
    assert_eq!(root.children.len(), 2);
    assert_eq!(game.nodes[root.children[0]].children.len(), 2);
    assert_eq!(game.result, "*");
    let evidence: i64 = query_scalar("SELECT count(*) FROM engine_runs")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(evidence, 0);
    println!(
        "explicit save: game={:?}, all {} nodes retained, no engine evidence",
        saved.game_id,
        game.nodes.len()
    );
}

#[tokio::test]
async fn invalid_empty_and_stale_saves_have_no_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let empty = TemporaryBoard::default();
    assert!(matches!(
        db.save_temporary(&empty, 0, 0).await.unwrap(),
        TemporarySave::Invalid(E::Empty)
    ));
    let board = tree();
    assert!(matches!(
        db.save_temporary(&board, 0, 0).await.unwrap(),
        TemporarySave::Invalid(E::Conflict)
    ));
    assert!(matches!(
        db.save_temporary(&board, board.revision(), 1)
            .await
            .unwrap(),
        TemporarySave::Conflict { .. }
    ));
    let mut conn = inspect(&dir).await;
    assert_eq!(counts(&mut conn).await, (0, 0, 0, 0, 0, 0));
}

#[tokio::test]
async fn write_failure_rolls_back_all_branches_and_preserves_existing_source() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let import = Import::prepare(Format::Pgn, "immutable source", "1.c4 {original} *").unwrap();
    let saved = db.save(&import).await.unwrap();
    let opened = db
        .workspace(Some((
            0,
            BoardAction::Open {
                game: saved[0].game_id.unwrap(),
                record: None,
            },
        )))
        .await
        .unwrap()
        .view
        .unwrap();
    let original = db
        .export(opened.record, opened.revision, true)
        .await
        .unwrap()
        .unwrap();
    let library_revision = db.summary().await.unwrap().revision;
    let board = tree();
    let before = format!("{:?}", board.view());
    let mut conn = inspect(&dir).await;
    let original_counts = counts(&mut conn).await;
    query(
        "CREATE TRIGGER fail_temporary BEFORE INSERT ON nodes WHEN NEW.san='c5'
           BEGIN SELECT RAISE(ABORT,'temporary save failure'); END",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    assert!(
        db.save_temporary(&board, board.revision(), library_revision)
            .await
            .is_err()
    );
    assert_eq!(counts(&mut conn).await, original_counts);
    assert_eq!(db.summary().await.unwrap().revision, library_revision);
    assert_eq!(format!("{:?}", board.view()), before);
    query("DROP TRIGGER fail_temporary")
        .execute(&mut conn)
        .await
        .unwrap();
    assert!(matches!(
        db.save_temporary(&board, board.revision(), library_revision)
            .await
            .unwrap(),
        TemporarySave::Saved { .. }
    ));
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(
        (current.revision, current.node, current.record),
        (opened.revision, opened.node, opened.record)
    );
    assert_eq!(
        db.export(opened.record, opened.revision, true)
            .await
            .unwrap()
            .unwrap(),
        original
    );
    assert_eq!(format!("{:?}", board.view()), before);
}

#[tokio::test]
async fn concurrent_explicit_saves_serialize_the_library_revision() {
    let dir = tempfile::tempdir().unwrap();
    let a = Library::open(dir.path()).await.unwrap();
    let b = Library::open(dir.path()).await.unwrap();
    let board = tree();
    let (a, b) = tokio::join!(
        a.save_temporary(&board, board.revision(), 0),
        b.save_temporary(&board, board.revision(), 0),
    );
    let outcomes = [a.unwrap(), b.unwrap()];
    assert_eq!(
        outcomes
            .iter()
            .filter(|o| matches!(o, TemporarySave::Saved { .. }))
            .count(),
        1
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|o| matches!(o, TemporarySave::Conflict { .. }))
            .count(),
        1
    );
    assert_eq!(counts(&mut inspect(&dir).await).await, (1, 1, 1, 5, 5, 1));
}

#[tokio::test]
async fn backups_contain_saved_trees_but_never_unsaved_moves() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut board = tree();
    let empty_backup = db.backup().await.unwrap();
    let TemporarySave::Saved { summary, .. } = db
        .save_temporary(&board, board.revision(), 0)
        .await
        .unwrap()
    else {
        panic!("expected explicit save");
    };
    let saved_backup = db.backup().await.unwrap();
    act(&mut board, A::Play("d7d5".into()));
    let unsaved_pgn = board.pgn(board.revision()).unwrap();

    assert!(
        db.restore(&empty_backup, summary.revision, 0)
            .await
            .unwrap()
    );
    assert_eq!(db.summary().await.unwrap().games, 0);
    let summary = db.summary().await.unwrap();
    let board_revision = db.workspace(None).await.unwrap().revision;
    assert!(
        db.restore(&saved_backup, summary.revision, board_revision)
            .await
            .unwrap()
    );
    let mut conn = inspect(&dir).await;
    assert_eq!(counts(&mut conn).await, (1, 1, 1, 5, 5, 1));
    let unsaved_count: i64 = query_scalar("SELECT count(*) FROM nodes WHERE san='d5'")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(unsaved_count, 0);
    assert_eq!(board.pgn(board.revision()).unwrap(), unsaved_pgn);
}
