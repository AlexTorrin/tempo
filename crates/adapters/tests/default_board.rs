use adapters::{Library, TemporarySave};
use game_library::{
    BoardAction as A, BoardNotice as N, BoardState, Decision, Format, Import, LibraryStore,
    TemporaryError, WorkspaceStore,
};
use sqlx::{Connection, SqliteConnection, query, query_scalar};

async fn change(db: &Library, revision: i64, action: A) -> BoardState {
    let state = db.workspace(Some((revision, action))).await.unwrap();
    assert_eq!(state.notice, N::Ready);
    state
}

async fn inspect(dir: &tempfile::TempDir) -> SqliteConnection {
    SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap()
}

async fn content_rows(conn: &mut SqliteConnection) -> i64 {
    query_scalar(
        "SELECT (SELECT count(*) FROM imports)+(SELECT count(*) FROM games)
         +(SELECT count(*) FROM nodes)+(SELECT count(*) FROM positions)
         +(SELECT count(*) FROM records)+(SELECT count(*) FROM engine_runs)
         +(SELECT count(*) FROM quick_jobs)",
    )
    .fetch_one(conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn default_moves_stay_in_memory_and_restart_keeps_only_selection_and_orientation() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let root = db.workspace(None).await.unwrap();
    assert!(root.view.is_none());
    assert_eq!(root.temporary.unwrap().position.legal.len(), 20);
    change(&db, 0, A::Play("e2e4".into())).await;
    change(&db, 1, A::First).await;
    change(&db, 2, A::Play("d2d4".into())).await;
    change(&db, 3, A::SelectTemporary(1)).await;
    let flipped = change(&db, 4, A::Flip).await;
    assert!(flipped.temporary.unwrap().black);
    let mut conn = inspect(&dir).await;
    assert_eq!(content_rows(&mut conn).await, 0);
    assert_eq!(db.summary().await.unwrap().revision, 0);
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let restored = db.workspace(None).await.unwrap();
    assert_eq!(restored.revision, 5);
    let view = restored.temporary.unwrap();
    assert_eq!(view.node, 0);
    assert!(view.black);
    assert!(view.children.is_empty());
    assert_eq!(
        db.workspace(Some((5, A::SelectTemporary(1))))
            .await
            .unwrap()
            .notice,
        N::Missing
    );
    assert!(matches!(
        db.save_current_temporary(5, 0).await.unwrap(),
        TemporarySave::Invalid(TemporaryError::Empty)
    ));
    assert_eq!(content_rows(&mut conn).await, 0);
}

#[tokio::test]
async fn explicit_save_retries_and_switches_never_merge_temporary_and_source_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    db.workspace(None).await.unwrap();
    change(&db, 0, A::Play("e2e4".into())).await;
    change(&db, 1, A::First).await;
    let temporary = change(&db, 2, A::Play("d2d4".into())).await;
    let TemporarySave::Saved { summary, saved } = db.save_current_temporary(3, 0).await.unwrap()
    else {
        panic!("expected save")
    };
    assert_eq!(saved.decision, Decision::Created);
    assert!(db.workspace(None).await.unwrap().temporary.is_some());
    assert!(matches!(
        db.save_current_temporary(3, 0).await.unwrap(),
        TemporarySave::Conflict { .. }
    ));
    let TemporarySave::Saved { saved: retry, .. } = db
        .save_current_temporary(3, summary.revision)
        .await
        .unwrap()
    else {
        panic!("expected duplicate")
    };
    assert_eq!(retry.import_id, saved.import_id);
    assert_eq!(retry.decision, Decision::Duplicate);
    let source = change(
        &db,
        3,
        A::Open {
            game: saved.game_id.unwrap(),
            record: None,
        },
    )
    .await;
    let source = source.view.unwrap();
    assert_eq!(source.children.len(), 2);
    assert!(
        db.workspace(Some((3, A::Play("c2c4".into()))))
            .await
            .unwrap()
            .notice
            == N::Conflict
    );
    assert!(matches!(
        db.save_current_temporary(3, summary.revision)
            .await
            .unwrap(),
        TemporarySave::Invalid(TemporaryError::Conflict)
    ));
    assert_eq!(
        db.workspace(Some((
            4,
            A::SelectTemporary(temporary.temporary.unwrap().node)
        )))
        .await
        .unwrap()
        .notice,
        N::Missing
    );
    let selected = change(&db, 4, A::Forward).await.view.unwrap();
    change(&db, 5, A::Default).await;
    let default = db.workspace(None).await.unwrap();
    assert!(default.view.is_none());
    assert!(default.temporary.unwrap().children.is_empty());
    assert!(db.export(selected.record, 6, true).await.unwrap().is_none());
    // Reopening the same source restores its own cursor, never a t: index.
    let selected_again = change(
        &db,
        6,
        A::Open {
            game: source.game,
            record: Some(source.record),
        },
    )
    .await
    .view
    .unwrap();
    assert_eq!(selected_again.node, selected.node);
    assert_eq!(selected_again.position.fen, selected.position.fen);
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let restored = db.workspace(None).await.unwrap();
    assert!(restored.temporary.is_none());
    assert_eq!(restored.view.unwrap().node, selected.node);
}

#[tokio::test]
async fn failed_metadata_or_save_write_retains_the_acknowledged_temporary_tree() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    db.workspace(None).await.unwrap();
    let mut conn = inspect(&dir).await;
    query(
        "CREATE TRIGGER fail_cursor BEFORE UPDATE ON workspace
           BEGIN SELECT RAISE(ABORT,'cursor failure'); END",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    assert!(
        db.workspace(Some((0, A::Play("e2e4".into()))))
            .await
            .is_err()
    );
    let root = db.workspace(None).await.unwrap();
    assert_eq!(root.revision, 0);
    assert!(root.temporary.unwrap().children.is_empty());
    query("DROP TRIGGER fail_cursor")
        .execute(&mut conn)
        .await
        .unwrap();
    let played = change(&db, 0, A::Play("e2e4".into()))
        .await
        .temporary
        .unwrap();
    query(
        "CREATE TRIGGER fail_save BEFORE INSERT ON nodes
           BEGIN SELECT RAISE(ABORT,'save failure'); END",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    assert!(db.save_current_temporary(1, 0).await.is_err());
    assert_eq!(content_rows(&mut conn).await, 0);
    assert_eq!(
        db.workspace(None)
            .await
            .unwrap()
            .temporary
            .unwrap()
            .position
            .fen,
        played.position.fen
    );
    query("DROP TRIGGER fail_save")
        .execute(&mut conn)
        .await
        .unwrap();
    assert!(matches!(
        db.save_current_temporary(1, 0).await.unwrap(),
        TemporarySave::Saved { .. }
    ));
}

#[tokio::test]
async fn migration_preserves_source_selection_and_restore_discards_unsaved_content() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    db.save(&Import::prepare(Format::Manual, "source", "e4 e5").unwrap())
        .await
        .unwrap();
    change(
        &db,
        0,
        A::Open {
            game: 1,
            record: None,
        },
    )
    .await;
    let source = change(&db, 1, A::Forward).await.view.unwrap();
    db.close().await;
    let mut conn = inspect(&dir).await;
    query("ALTER TABLE workspace DROP COLUMN default_board")
        .execute(&mut conn)
        .await
        .unwrap();
    query("DELETE FROM _sqlx_migrations WHERE version=15")
        .execute(&mut conn)
        .await
        .unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let upgraded = db.workspace(None).await.unwrap();
    assert_eq!(upgraded.view.unwrap().node, source.node);
    change(&db, 2, A::Default).await;
    let backup = db.backup().await.unwrap();
    change(&db, 3, A::Play("c2c4".into())).await;
    assert!(db.restore(&backup, 1, 4).await.unwrap());
    let restored = db.workspace(None).await.unwrap();
    assert_eq!(restored.revision, 5);
    assert!(restored.view.is_none());
    assert!(restored.temporary.unwrap().children.is_empty());
    assert_eq!(
        db.workspace(Some((4, A::Play("d2d4".into()))))
            .await
            .unwrap()
            .notice,
        N::Conflict
    );
    let source_again = change(
        &db,
        5,
        A::Open {
            game: 1,
            record: None,
        },
    )
    .await
    .view
    .unwrap();
    assert_eq!(source_again.node, source.node);
}

#[tokio::test]
async fn peer_navigation_invalidates_temporary_save_and_old_local_indices() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let peer = Library::open(dir.path()).await.unwrap();
    db.workspace(None).await.unwrap();
    change(&db, 0, A::Play("e2e4".into())).await;
    peer.save(&Import::prepare(Format::Manual, "peer", "c4").unwrap())
        .await
        .unwrap();
    change(
        &peer,
        1,
        A::Open {
            game: 1,
            record: None,
        },
    )
    .await;
    assert!(matches!(
        db.save_current_temporary(1, 1).await.unwrap(),
        TemporarySave::Conflict { .. }
    ));
    assert_eq!(db.summary().await.unwrap().games, 1);
    change(&peer, 2, A::Default).await;
    let fresh = db.workspace(None).await.unwrap();
    assert_eq!(fresh.revision, 3);
    assert!(fresh.temporary.unwrap().children.is_empty());
    assert_eq!(
        db.workspace(Some((1, A::SelectTemporary(1))))
            .await
            .unwrap()
            .notice,
        N::Conflict
    );
}
