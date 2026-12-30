use super::{PROCESS_TEST, install, request, run};
use adapters::{CancellationToken, Library};
use engine::{Queue, Settings};
use game_library::{BoardAction, Format, Import, LibraryStore, WorkspaceStore};
use plugins::{BoardReader, Call, Capability, Error, LineId, LineReader, Registry, Snapshot, Tool};
use std::num::NonZeroU64;

const SESSION: NonZeroU64 = NonZeroU64::MIN;
const ANNOTATE: &str =
    r#"{"snapshotId":1,"sequence":0,"factIds":[],"lineIds":[{"runId":1,"pv":1}]}"#;

fn registry() -> Registry {
    Registry::new(
        SESSION,
        &[(Tool::BoardAnnotate, 1), (Tool::BoardPlay, 1)],
        &[Capability::AnnotateBoard, Capability::PlayBoard],
    )
    .unwrap()
}

fn call<'a>(id: &'static str, arguments: &'a str) -> Call<'a> {
    Call {
        session: SESSION,
        id,
        version: 1,
        arguments,
    }
}

fn play(sequence: u64, steps: usize) -> String {
    serde_json::json!({"snapshotId":1,"sequence":sequence,"overlayId":1,"lineId":{"runId":1,"pv":1},"steps":steps}).to_string()
}

async fn setup(dir: &std::path::Path) -> (Library, Queue, Snapshot) {
    let db = Library::open(dir).await.unwrap();
    let game = db
        .save(&Import::prepare(Format::Pgn, "preview", "1.d4 {play h4} *").unwrap())
        .await
        .unwrap()[0]
        .game_id
        .unwrap();
    db.workspace(Some((0, BoardAction::Open { game, record: None })))
        .await
        .unwrap();
    let queue = Queue::pinned(install(dir), db.engine_cache(), 1, 16)
        .await
        .unwrap();
    assert_eq!(run(&queue, request(100)).await.unwrap().id, 1);
    let root = db.snapshot(1).await.unwrap();
    (db, queue, root)
}

#[tokio::test]
async fn verified_preview_restores_without_editing_source() {
    let _guard = PROCESS_TEST.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let (db, queue, root) = setup(dir.path()).await;
    let reader = db.engine_lines(&queue, Settings::default(), 100, 1);
    let mut reg = registry();
    let stop = CancellationToken::new();
    let overlay = reg
        .annotate(call("board.annotate", ANNOTATE), &root, &reader, &stop)
        .await
        .unwrap();
    assert_eq!(overlay.arrow.uci, "e2e4");
    assert_eq!(overlay.arrow.san, "e4");
    assert_eq!(overlay.length, 2);
    let first = reg
        .play(call("board.play", &play(1, 1)), &db, &stop)
        .await
        .unwrap();
    assert!(first.fen.contains(" b KQkq e3 "));
    assert_eq!(db.snapshot(1).await.unwrap(), root);
    let second = reg
        .play(call("board.play", &play(2, 2)), &db, &stop)
        .await
        .unwrap();
    assert_eq!(second.last_move.as_ref().unwrap().san, "e5");
    let end = reg
        .play(call("board.play", &play(3, 0)), &db, &stop)
        .await
        .unwrap();
    assert_eq!(end.fen, root.fen);
    assert_eq!(end.root, root);
    assert_eq!(
        reg.play(call("board.play", &play(4, 1)), &db, &stop)
            .await
            .unwrap_err(),
        Error::Stale
    );
    let view = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(view.children.len(), 1);
    assert_eq!(view.children[0].san.as_deref(), Some("d4"));
    assert_eq!(db.snapshot(1).await.unwrap(), root);
    println!(
        "{overlay:?} -> {} -> {} -> restored {} at sequence {}",
        first.fen, second.fen, end.fen, end.sequence
    );
}

#[tokio::test]
async fn obsolete_or_forged_events_do_not_advance_preview() {
    let _guard = PROCESS_TEST.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let (db, queue, root) = setup(dir.path()).await;
    let reader = db.engine_lines(&queue, Settings::default(), 100, 1);
    let mut reg = registry();
    let stop = CancellationToken::new();
    let forged = ANNOTATE.replace("[]", r#"["fake"]"#);
    assert_eq!(
        reg.annotate(call("board.annotate", &forged), &root, &reader, &stop)
            .await
            .unwrap_err(),
        Error::InvalidArguments
    );
    reg.annotate(call("board.annotate", ANNOTATE), &root, &reader, &stop)
        .await
        .unwrap();
    for (json, error) in [
        (play(0, 0), Error::Stale),
        (play(2, 1), Error::Stale),
        (play(1, 3), Error::InvalidArguments),
        (play(1, 1).replace("\"pv\":1", "\"pv\":2"), Error::Stale),
        (
            play(1, 1).replace("\"overlayId\":1", "\"overlayId\":2"),
            Error::Stale,
        ),
    ] {
        assert_eq!(
            reg.play(call("board.play", &json), &db, &stop)
                .await
                .unwrap_err(),
            error
        );
    }
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert_eq!(
        reg.play(call("board.play", &play(1, 1)), &db, &cancelled)
            .await
            .unwrap_err(),
        Error::Cancelled
    );
    reg.play(call("board.play", &play(1, 1)), &db, &stop)
        .await
        .unwrap();
    assert_eq!(
        reg.play(call("board.play", &play(1, 1)), &db, &stop)
            .await
            .unwrap_err(),
        Error::Stale
    );
    db.workspace(Some((1, BoardAction::Forward))).await.unwrap();
    assert_eq!(
        reg.play(call("board.play", &play(2, 0)), &db, &stop)
            .await
            .unwrap_err(),
        Error::Stale
    );
    assert_eq!(reg.preview_sequence(), 2);
    assert!(db.snapshot(2).await.unwrap().fen.contains("3P4"));
}

#[tokio::test]
async fn identical_fen_without_repetition_history_cannot_use_the_run() {
    let _guard = PROCESS_TEST.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let (db, queue, _) = setup(dir.path()).await;
    let mut job = request(100);
    for san in ["Nf3", "Nf6", "Ng1", "Ng8"] {
        job.line.play_san(san).unwrap();
    }
    let fen = job.line.current().fen();
    let run_id = run(&queue, job).await.unwrap().id;
    let game = db
        .save(&Import::prepare(Format::Fen, "study", &fen).unwrap())
        .await
        .unwrap()[0]
        .game_id
        .unwrap();
    db.workspace(Some((1, BoardAction::Open { game, record: None })))
        .await
        .unwrap();
    let study = db.snapshot(2).await.unwrap();
    assert_eq!(study.fen, fen);
    let reader = db.engine_lines(&queue, Settings::default(), 100, run_id);
    assert_eq!(
        reader.resolve(&study, LineId { run_id, pv: 1 }).await,
        Err(Error::InvalidResponse)
    );
}

#[tokio::test]
async fn rejects_incompatible_corrupt_and_unselected_runs() {
    let _guard = PROCESS_TEST.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let (db, queue, root) = setup(dir.path()).await;
    let id = LineId { run_id: 1, pv: 1 };
    let settings = Settings::default();
    let reader = db.engine_lines(&queue, settings, 100, 1);
    assert_eq!(
        reader.resolve(&root, LineId { run_id: 2, ..id }).await,
        Err(Error::Denied)
    );
    assert_eq!(
        reader.resolve(&root, LineId { pv: 2, ..id }).await,
        Err(Error::InvalidArguments)
    );
    let mut other = root.clone();
    other.record_id += 1;
    assert_eq!(reader.resolve(&other, id).await, Err(Error::Stale));
    for (settings, nodes) in [
        (settings, 101),
        (
            Settings {
                hash_mib: 8,
                ..settings
            },
            100,
        ),
    ] {
        assert_eq!(
            db.engine_lines(&queue, settings, nodes, 1)
                .resolve(&root, id)
                .await,
            Err(Error::InvalidResponse)
        );
    }
    db.workspace(Some((1, BoardAction::Forward))).await.unwrap();
    assert_eq!(
        reader.resolve(&db.snapshot(2).await.unwrap(), id).await,
        Err(Error::InvalidResponse)
    );
    db.workspace(Some((2, BoardAction::First))).await.unwrap();
    let pool = sqlx::SqlitePool::connect(dir.path().join("tempo.sqlite3").to_str().unwrap())
        .await
        .unwrap();
    sqlx::query("UPDATE engine_runs SET checksum=zeroblob(32)")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        reader.resolve(&db.snapshot(3).await.unwrap(), id).await,
        Err(Error::InvalidResponse)
    );
}
