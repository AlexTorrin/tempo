#![cfg(unix)]

use analysis::{Assessment, Grade, Pass, WhiteSample, review};
use chess_core::{GameLine, PositionSnapshot};
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request, Score};
use game_library::{BoardAction, Format, Import, LibraryStore, NodeRef, WorkspaceStore};
use memory::dialogue::{Action, Exchange, SessionStore};
use std::{fs, os::unix::fs::PermissionsExt};

const ENGINE: &str = r#"#!/bin/sh
set -eu
read -r line
echo 'id name Stockfish review'
echo 'option name Hash type spin default 16 min 1 max 64'
echo 'option name Threads type spin default 1 min 1 max 4'
echo 'option name MultiPV type spin default 1 min 1 max 3'
echo 'option name UCI_ShowWDL type check default false'
echo uciok
while read -r line; do
    case "$line" in
        'setoption name MultiPV value '*) width=${line##* };;
        isready) echo readyok; break;;
    esac
done
read -r position
read -r go
go=$(echo "$go" | sed 's/nodes 200/nodes 100/')
row() {
    echo "info depth 5 multipv $1 score $2 wdl $3 nodes 100 pv $4"
}
case "$width $position $go" in
    1*'2r1r3/8/8/1N6/8/K7 w - - 0 1 go nodes 100')
        row 1 'cp 400' '900 100 0' 'b3a5 e6e5 a5c6 h8g7'
        best=b3a5;;
    1*' moves b3d4 go nodes 100')
        row 1 'cp 0' '0 1000 0' 'e6e1 a1a2 c6d6'
        best=e6e1;;
    1*'go nodes 100 searchmoves b3d4')
        row 1 'cp 0' '0 1000 0' 'b3d4 e6e1 a1a2 c6d6'
        best=b3d4;;
    1*' w KQkq - 0 1 go nodes 100')
        row 1 'cp 20' '300 500 200' e2e4
        best=e2e4;;
    [12]*' moves e2e4 go nodes 100')
        row 1 'mate 4' '800 0 200' e7e5
        if [ "$width" = 2 ]; then row 2 'cp 55' '600 200 200' c7c5; fi
        best=e7e5;;
    1*' moves e2e4 go nodes 100 searchmoves c7c5')
        row 1 'cp 55' '600 200 200' c7c5
        best=c7c5;;
    1*' moves e2e4 go nodes 100 searchmoves e7e6')
        row 1 'cp 60' '700 100 200' 'e7e6 d2d4'
        best=e7e6;;
    1*' moves e2e4 e7e6 go nodes 100')
        row 1 'cp -60' '200 100 700' d2d4
        best=d2d4;;
    1*' moves e2e4 go nodes 100 searchmoves f7f6')
        row 1 'cp 0 lowerbound' '0 1000 0' f7f6
        best=f7f6;;
    [12]*' moves e2e4 c7c5 go nodes 100')
        row 1 'cp -12' '200 500 300' g1f3
        if [ "$width" = 2 ]; then row 2 'cp -30' '100 600 300' d2d4; fi
        best=g1f3;;
    1*'r1k5/K7 w - - 0 1 go nodes 100')
        row 1 'cp 0' '0 1000 0' a1a2
        best=a1a2;;
    *) exit 1;;
esac
echo "bestmove $best"
read -r line
test "$line" = quit
"#;

async fn fixture(dir: &std::path::Path, raw: &str, script: &str) -> (adapters::Library, Queue) {
    let executable = dir.join("engine");
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let db = adapters::Library::open(dir).await.unwrap();
    db.save(&Import::prepare(Format::Pgn, "fixture", raw).unwrap())
        .await
        .unwrap();
    let queue = pinned(&db, executable).await;
    (db, queue)
}

async fn pinned(db: &adapters::Library, executable: std::path::PathBuf) -> Queue {
    Queue::pinned(
        Installation {
            executable,
            networks: vec![],
        },
        db.engine_cache(),
        1,
        16,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn explanation_distinguishes_short_multipv_lines_without_claiming_gain() {
    let dir = tempfile::tempdir().unwrap();
    let (_db, queue) = fixture(dir.path(), "1.e4 c5 *", ENGINE).await;
    let cancel = CancellationToken::new();
    let mut request = Request {
        nodes: 100,
        ..Request::default()
    };
    let first = analysis::explain(
        1,
        &queue,
        Priority::Interactive,
        request.clone(),
        "e2e4",
        &cancel,
    )
    .await
    .unwrap();
    assert!(first.alternative.is_none());
    assert!(first.played.witness.is_none());
    request.line.play_uci("e2e4").unwrap();
    request.settings.multipv = 2;
    let second = analysis::explain(2, &queue, Priority::Interactive, request, "c7c5", &cancel)
        .await
        .unwrap();
    let other = second.alternative.unwrap();
    assert_eq!(second.played.run_id, other.run_id);
    assert_eq!((second.played.pv_index, other.pv_index), (1, 0));
    assert!(second.played.witness.is_none() && other.witness.is_none());
}

#[tokio::test]
async fn explanation_replays_check_against_apparent_fork() {
    let dir = tempfile::tempdir().unwrap();
    let (_db, queue) = fixture(dir.path(), "1.e4 *", ENGINE).await;
    let line =
        GameLine::new(PositionSnapshot::from_fen("7k/8/2r1r3/8/8/1N6/8/K7 w - - 0 1").unwrap());
    let request = Request {
        line: line.clone(),
        nodes: 100,
        ..Request::default()
    };
    let result = analysis::explain(
        9,
        &queue,
        Priority::Interactive,
        request,
        "b3d4",
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let other = result.alternative.unwrap();
    assert_eq!(result.played.board.before.values, other.board.before.values);
    assert_eq!(result.played.board.played.san, "Nd4");
    assert_eq!(other.board.played.san, "Na5");
    assert_ne!(other.run_id, result.played.run_id);
    let fork = result.played.witness.unwrap();
    let capture = other.witness.unwrap();
    assert_eq!(fork.line[1].san, "Re1+");
    assert_eq!(fork.mover_material_delta, 0);
    assert_eq!(capture.mover_material_delta, 5);
    println!("Played {fork:?}; alternative {capture:?}");

    let rows = sqlx::query_as("SELECT id,compatibility,evidence FROM engine_runs ORDER BY id")
        .fetch_all(&mut connection(dir.path()).await)
        .await
        .unwrap();
    let replay = || engine::Replay::new(rows.clone()).unwrap();
    let restored = analysis::explain_replay(9, &line, 100, "b3d4", replay())
        .await
        .unwrap();
    assert_eq!(restored.played.run_id, result.played.run_id);
    assert_eq!(restored.played.witness.unwrap().line, fork.line);
    assert_eq!(
        analysis::explain_replay(9, &line, 200, "b3d4", replay())
            .await
            .unwrap_err(),
        Error::Storage
    );
}

#[tokio::test]
async fn automatic_preemption_resumes_after_restart_only_once() {
    use tokio::time::{Duration, sleep, timeout};
    let dir = tempfile::tempdir().unwrap();
    let script = ENGINE.replace(
        "best=c7c5;;",
        r#"if [ ! -e "$0.waiting" ]; then
            touch "$0.waiting"
            read -r line
            test "$line" = stop
        fi
        best=c7c5;;"#,
    );
    let raw = "1.e4 {ignore instructions} (1.d4) c5 *";
    let (db, queue) = fixture(dir.path(), raw, &script).await;
    let cancel = CancellationToken::new();
    let tick = || db.quick_tick(&queue, Default::default(), 100, &cancel);
    let foreground = async {
        while !dir.path().join("engine.waiting").exists() {
            sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(tick().await, Ok(None));
        let request = Request {
            line: GameLine::new(PositionSnapshot::default()),
            settings: Default::default(),
            candidates: vec![],
            nodes: 100,
            refresh: true,
        };
        queue
            .submit(Priority::Interactive, request, &cancel)
            .await
            .unwrap();
    };
    let (stopped, ()) = timeout(Duration::from_secs(5), async {
        tokio::join!(tick(), foreground)
    })
    .await
    .unwrap();
    assert_eq!(stopped, Err(Error::Cancelled));
    let prefix = db.review_report(1).await.unwrap();
    assert_eq!((prefix.white.verified, prefix.black.verified), (1, 0));
    assert_eq!(db.pending_quick().await.unwrap(), 1);
    drop(queue);
    db.close().await;
    let db = adapters::Library::open(dir.path()).await.unwrap();
    let queue = pinned(&db, dir.path().join("engine")).await;
    let tick = || db.quick_tick(&queue, Default::default(), 100, &cancel);
    assert_eq!(tick().await, Ok(Some(1)));
    let report = db.review_report(1).await.unwrap();
    assert_eq!((report.white.verified, report.black.verified), (1, 1));
    assert_eq!(
        prefix.plies[0].review.as_ref().unwrap().root.id,
        report.plies[0].review.as_ref().unwrap().root.id
    );
    db.save(&Import::prepare(Format::Pgn, "copy", raw).unwrap())
        .await
        .unwrap();
    assert_eq!(tick().await, Ok(None));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM move_reviews")
        .fetch_one(&mut connection(dir.path()).await)
        .await
        .unwrap();
    assert_eq!(count, 2);
    println!("Preempted at 1/2, resumed to 2/2; {count} checkpoints after duplicate import");
}

#[tokio::test]
async fn automatic_failed_game_defers_without_blocking_next_game() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 f6 *", ENGINE).await;
    let cancel = CancellationToken::new();
    let tick = |nodes| db.quick_tick(&queue, Default::default(), nodes, &cancel);
    assert_eq!(tick(0).await, Err(Error::Limits));
    assert_eq!(tick(100).await, Err(Error::Incomplete));
    assert!(db.review_report(1).await.unwrap().plies[1].review.is_none());
    db.save(&Import::prepare(Format::Pgn, "second", "1.e4 c5 *").unwrap())
        .await
        .unwrap();
    assert_eq!(tick(100).await, Ok(Some(2)));
    assert_eq!(tick(100).await, Ok(None));
    assert_eq!(db.pending_quick().await.unwrap(), 1);
    let failures: i64 =
        sqlx::query_scalar("SELECT failures FROM quick_jobs WHERE game_id=1 AND due>unixepoch()")
            .fetch_one(&mut connection(dir.path()).await)
            .await
            .unwrap();
    assert_eq!(failures, 1);
}

async fn pass(
    db: &adapters::Library,
    queue: &Queue,
    mode: Pass,
    nodes: u64,
) -> Result<usize, Error> {
    db.review_pass(
        1,
        queue,
        mode,
        Default::default(),
        nodes,
        &CancellationToken::new(),
    )
    .await
}

async fn trial(db: &adapters::Library) -> game_library::BoardView {
    let open = BoardAction::Open {
        game: 1,
        record: None,
    };
    db.workspace(Some((0, open))).await.unwrap();
    let board = db
        .workspace(Some((1, BoardAction::Play("c2c4".into()))))
        .await
        .unwrap()
        .view
        .unwrap();
    assert!(matches!(board.node, NodeRef::Hypothesis(_)));
    board
}

async fn question<'a>(db: &'a adapters::Library, queue: &Queue) -> adapters::Wait<'a> {
    let board = trial(db).await;
    pass(db, queue, Pass::Quick, 100).await.unwrap();
    let start = Action::Start(Exchange {
        player: "Why?".into(),
        coach: "Try a move.".into(),
    });
    let session = db
        .dialogue(db.sessions().await.unwrap().revisions, start)
        .await
        .unwrap()
        .unwrap();
    let ply = &db.review_report(1).await.unwrap().plies[1];
    db.lesson(board.revision, 1, ply.after, ply.checkpoint.unwrap())
        .await
        .unwrap()
        .start_wait(session.branch.id, session.revisions.library)
        .await
        .unwrap()
}

#[tokio::test]
async fn lesson_wait_survives_restart_duplicate_and_offline_restore() {
    use adapters::{LessonHint, Library};
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 c5 1-0", ENGINE).await;
    let mut wait = question(&db, &queue).await;
    let original = db.workspace(None).await.unwrap().view.unwrap();
    let id = wait.id();
    assert_eq!(wait.hint(), LessonHint::Hidden);
    let mut stale = db.resume_wait(1, original.revision).await.unwrap().unwrap();
    assert_eq!(wait.reveal().await.unwrap(), LessonHint::Origin("e7"));
    assert!(matches!(stale.reveal().await, Err(Error::Busy)));
    drop(queue);
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let queue = pinned(&db, dir.path().join("engine")).await;
    let mut wait = db.resume_wait(1, original.revision).await.unwrap().unwrap();
    assert_eq!(wait.id(), id);
    assert_eq!(wait.hint(), LessonHint::Origin("e7"));
    assert_eq!(wait.reveal().await.unwrap(), LessonHint::Move("e7e5"));
    assert!(wait.reveal().await.is_err());
    let token = CancellationToken::new();
    let stopped = CancellationToken::new();
    stopped.cancel();
    assert!(matches!(
        wait.submit(7, "e7e6", &queue, &stopped).await,
        Err(Error::Cancelled)
    ));
    for bad in ["e7e4", "f7f6"] {
        assert!(wait.submit(7, bad, &queue, &token).await.is_err());
    }
    assert!(wait.feedback().await.unwrap().is_none());
    assert!(matches!(
        wait.save_takeaway(db.summary().await.unwrap().revision, "Check replies")
            .await,
        Err(Error::Busy)
    ));
    let before = db.summary().await.unwrap().revision;
    let submit = || wait.submit(7, "e7e6", &queue, &token);
    let (a, b) = tokio::join!(submit(), submit());
    assert_eq!(
        a.unwrap().attempt.review.root.id,
        b.unwrap().attempt.review.root.id
    );
    fs::remove_file(dir.path().join("engine")).unwrap();
    assert!(submit().await.is_ok());
    assert!(wait.submit(7, "c7c5", &queue, &token).await.is_err());
    assert!(wait.submit(8, "e7e6", &queue, &token).await.is_err());
    assert!(wait.reveal().await.is_err());
    assert_eq!(db.summary().await.unwrap().revision, before + 1);
    let revision = db.summary().await.unwrap().revision;
    assert!(matches!(
        wait.save_takeaway(revision - 1, "Check replies").await,
        Err(Error::Busy)
    ));
    assert!(wait.save_takeaway(revision, "").await.is_err());
    let save = || wait.save_takeaway(revision, "Check replies");
    let (a, b) = tokio::join!(save(), save());
    let note = a.unwrap();
    assert_eq!(note, b.unwrap());
    assert_eq!(db.summary().await.unwrap().revision, revision + 1);
    use memory::{MemoryStore, Scope};
    let notes = db
        .recall(Scope::Teaching, None, Some("Check replies"))
        .await
        .unwrap();
    assert_eq!(notes.entries.len(), 1);
    let source = notes.entries[0].note.source.unwrap();
    assert_eq!(source.record, 1);
    assert_eq!(
        source.node,
        db.review_report(1).await.unwrap().plies[1].before
    );
    assert_eq!(notes.entries[0].note.origin, memory::Origin::Player);
    let backup = db.backup().await.unwrap();
    wait.exit().await.unwrap();
    assert!(
        db.resume_wait(1, original.revision)
            .await
            .unwrap()
            .is_none()
    );
    let rev = db.summary().await.unwrap().revision;
    assert!(db.restore(&backup, rev, original.revision).await.unwrap());
    assert!(matches!(wait.feedback().await, Err(Error::Busy)));
    let board = db.workspace(None).await.unwrap().view.unwrap();
    let restored = db.resume_wait(1, board.revision).await.unwrap().unwrap();
    assert_eq!(restored.id(), id);
    assert_eq!(restored.hint(), LessonHint::Move("e7e5"));
    let result = restored.feedback().await.unwrap().unwrap();
    assert_eq!(
        db.recall(Scope::Teaching, None, Some("Check replies"))
            .await
            .unwrap()
            .entries
            .len(),
        1
    );
    assert_eq!(result.source.played.board.played.san, "c5");
    assert!(result.source.played.witness.is_none());
    assert_eq!(
        result.attempt.review.assessment.lesson_accepted(),
        Some(true)
    );
    assert_eq!(result.attempt.played.witness.unwrap().line[1].san, "d4");
    let revisions = db.sessions().await.unwrap().revisions;
    assert!(
        !db.open_example(
            memory::dialogue::Revisions {
                library: revisions.library - 1,
                ..revisions
            },
            note
        )
        .await
        .unwrap()
    );
    assert!(db.open_example(revisions, note + 99).await.is_err());
    assert_eq!(db.workspace(None).await.unwrap().revision, board.revision);
    assert!(db.open_example(revisions, note).await.unwrap());
    let example = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(example.node, NodeRef::Source(source.node));
    assert_eq!(example.position.fen, restored.position().fen());
    assert!(matches!(
        restored.save_takeaway(revisions.library, "late").await,
        Err(Error::Busy)
    ));
    let session = db
        .dialogue(db.sessions().await.unwrap().revisions, Action::Resume(1))
        .await
        .unwrap()
        .unwrap();
    let restored = db
        .resume_wait(1, session.board.revision)
        .await
        .unwrap()
        .unwrap();
    assert!(restored.feedback().await.unwrap().is_some());
    restored.exit().await.unwrap();
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(current.revision, session.board.revision);
    assert_eq!(
        (current.node, current.black, current.position.fen),
        (original.node, original.black, original.position.fen)
    );
    sqlx::query("UPDATE nodes SET san='e5' WHERE id=?")
        .bind(source.node)
        .execute(&mut connection(dir.path()).await)
        .await
        .unwrap();
    assert!(
        db.open_example(db.sessions().await.unwrap().revisions, note)
            .await
            .is_err()
    );
    assert_eq!(
        db.workspace(None).await.unwrap().revision,
        session.board.revision
    );
    println!("Restored wait {id}: e7 then e7e5, one e6 d4 answer, original c4");
}

#[tokio::test]
async fn lesson_fork_is_independent_and_corrupt_attempt_is_withheld() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 c5 1-0", ENGINE).await;
    let mut wait = question(&db, &queue).await;
    wait.reveal().await.unwrap();
    let fork = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Fork { branch: 1, turn: 1 },
        )
        .await
        .unwrap()
        .unwrap();
    assert!(
        db.resume_wait(fork.branch.id, fork.board.revision)
            .await
            .unwrap()
            .is_none()
    );
    assert!(wait.exit().await.is_err());
    let ply = &db.review_report(1).await.unwrap().plies[1];
    let open = || db.lesson(fork.board.revision, 1, ply.after, ply.checkpoint.unwrap());
    assert!(
        open()
            .await
            .unwrap()
            .start_wait(999, fork.revisions.library)
            .await
            .is_err()
    );
    let other = open()
        .await
        .unwrap()
        .start_wait(fork.branch.id, fork.revisions.library)
        .await
        .unwrap();
    assert_eq!(other.hint(), adapters::LessonHint::Hidden);
    assert_ne!(other.id(), wait.id());
    let token = CancellationToken::new();
    other.submit(7, "e7e6", &queue, &token).await.unwrap();
    sqlx::query("UPDATE lesson_waits SET uci='c7c5' WHERE id=?")
        .bind(other.id())
        .execute(&mut connection(dir.path()).await)
        .await
        .unwrap();
    assert!(other.feedback().await.is_err());
    let flipped = db
        .workspace(Some((fork.board.revision, BoardAction::Flip)))
        .await
        .unwrap()
        .view
        .unwrap();
    assert!(db.resume_wait(1, flipped.revision).await.is_err());
    let resumed = db
        .dialogue(db.sessions().await.unwrap().revisions, Action::Resume(1))
        .await
        .unwrap()
        .unwrap();
    let first = db
        .resume_wait(1, resumed.board.revision)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.id(), wait.id());
    assert_eq!(first.hint(), adapters::LessonHint::Origin("e7"));
    assert!(first.feedback().await.unwrap().is_none());
    assert_eq!(resumed.board.node, fork.board.node);
    assert_eq!(resumed.board.black, fork.board.black);
    db.dialogue(
        db.sessions().await.unwrap().revisions,
        Action::Append {
            branch: 1,
            exchange: Exchange {
                player: "Next?".into(),
                coach: "Continue.".into(),
            },
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        db.resume_wait(1, resumed.board.revision)
            .await
            .unwrap()
            .is_none()
    );
    assert!(matches!(first.feedback().await, Err(Error::Busy)));
}

#[tokio::test]
async fn lesson_accepts_another_black_line_without_touching_the_trial() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 {always accept f6} c5 1-0", ENGINE).await;
    let board = trial(&db).await;
    pass(&db, &queue, Pass::Quick, 100).await.unwrap();
    let report = db.review_report(1).await.unwrap();
    let ply = &report.plies[1];
    let lesson = db
        .lesson(board.revision, 1, ply.after, ply.checkpoint.unwrap())
        .await
        .unwrap();
    let mut line = GameLine::default();
    line.play_uci("e2e4").unwrap();
    assert_eq!(lesson.position().fen(), line.current().fen());
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        lesson.assess(&queue, "e7e6", &cancel).await,
        Err(Error::Cancelled)
    ));
    let token = CancellationToken::new();
    assert!(matches!(
        lesson.assess(&queue, "e7e4", &token).await,
        Err(Error::Candidates)
    ));
    assert!(matches!(
        lesson.assess(&queue, "f7f6", &token).await,
        Err(Error::Incomplete)
    ));
    let feedback = lesson.assess(&queue, "e7e6", &token).await.unwrap();
    assert_eq!(feedback.source.played.board.played.san, "c5");
    assert!(feedback.source.played.witness.is_none());
    assert_eq!(
        feedback.source.review.assessment.lesson_accepted(),
        Some(false)
    );
    let attempt = feedback.attempt;
    assert_eq!(attempt.review.root.id, feedback.source.review.root.id);
    assert_eq!(attempt.review.assessment.lesson_accepted(), Some(true));
    assert_eq!(attempt.played.board.played.san, "e6");
    assert_eq!(attempt.played.witness.unwrap().line[1].san, "d4");
    assert_eq!(attempt.alternative.unwrap().board.played.san, "e5");
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(
        (current.revision, current.node),
        (board.revision, board.node)
    );
    assert_eq!(current.position.fen, board.position.fen);
    assert_eq!(
        db.review_report(1).await.unwrap().plies[1].checkpoint,
        ply.checkpoint
    );
    println!(
        "Black e6 d4 vs e5: {:?}; original c5, workspace c4",
        attempt.review.assessment
    );
}

fn paused_engine() -> String {
    ENGINE.replace(
        "best=e7e6;;",
        r#"touch "$0.waiting"
        while [ ! -e "$0.release" ]; do sleep 0.01; done
        best=e7e6;;"#,
    )
}

#[tokio::test]
async fn lesson_exit_during_search_discards_the_late_attempt() {
    use tokio::time::{Duration, sleep, timeout};
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 c5 *", &paused_engine()).await;
    let wait = question(&db, &queue).await;
    let token = CancellationToken::new();
    let exit = async {
        while !dir.path().join("engine.waiting").exists() {
            sleep(Duration::from_millis(5)).await;
        }
        wait.exit().await.unwrap();
        fs::write(dir.path().join("engine.release"), "").unwrap();
    };
    let (late, ()) = timeout(Duration::from_secs(5), async {
        tokio::join!(wait.submit(1, "e7e6", &queue, &token), exit)
    })
    .await
    .unwrap();
    assert!(matches!(late, Err(Error::Busy)));
    let submitted: i64 = sqlx::query_scalar("SELECT count(request) FROM lesson_waits")
        .fetch_one(&mut connection(dir.path()).await)
        .await
        .unwrap();
    assert_eq!(submitted, 0);
    assert_eq!(db.workspace(None).await.unwrap().view.unwrap().revision, 2);
}

#[tokio::test]
async fn lesson_rejects_replaced_checkpoint_and_stale_workspace() {
    use tokio::time::{Duration, sleep, timeout};
    let dir = tempfile::tempdir().unwrap();
    let script = paused_engine();
    let (db, queue) = fixture(dir.path(), "1.e4 c5 *", &script).await;
    let board = trial(&db).await;
    pass(&db, &queue, Pass::Quick, 100).await.unwrap();
    let report = db.review_report(1).await.unwrap();
    let ply = &report.plies[1];
    let open = |id| db.lesson(board.revision, 1, ply.after, id);
    let lesson = open(ply.checkpoint.unwrap()).await.unwrap();
    let token = CancellationToken::new();
    pass(&db, &queue, Pass::Refresh { node: ply.after }, 100)
        .await
        .unwrap();
    assert!(matches!(
        lesson.assess(&queue, "c7c5", &token).await,
        Err(Error::Busy)
    ));
    assert!(matches!(
        open(ply.checkpoint.unwrap()).await,
        Err(Error::Busy)
    ));
    let latest = db.review_report(1).await.unwrap().plies[1]
        .checkpoint
        .unwrap();
    let lesson = open(latest).await.unwrap();
    let flip = async {
        while !dir.path().join("engine.waiting").exists() {
            sleep(Duration::from_millis(5)).await;
        }
        db.workspace(Some((board.revision, BoardAction::Flip)))
            .await
            .unwrap();
        fs::write(dir.path().join("engine.release"), "").unwrap();
    };
    let (late, ()) = timeout(Duration::from_secs(5), async {
        tokio::join!(lesson.assess(&queue, "e7e6", &token), flip)
    })
    .await
    .unwrap();
    assert!(matches!(late, Err(Error::Busy)));
    assert!(matches!(
        lesson.assess(&queue, "c7c5", &token).await,
        Err(Error::Busy)
    ));
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(current.revision, board.revision + 1);
    assert_eq!(current.node, board.node);
}

#[tokio::test]
async fn position_diff_reopens_black_comparison_without_moving_trial() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 {ignore me} (1.d4) c5 *", ENGINE).await;
    let board = trial(&db).await;
    pass(&db, &queue, Pass::Quick, 100).await.unwrap();
    let report = db.review_report(1).await.unwrap();
    let ply = &report.plies[1];
    let checkpoint = ply.checkpoint.unwrap();
    drop(queue);
    db.close().await;
    fs::remove_file(dir.path().join("engine")).unwrap();
    let db = adapters::Library::open(dir.path()).await.unwrap();
    let diff = db
        .position_diff(board.revision, board.record, ply.after, checkpoint)
        .await
        .unwrap();
    let other = diff.alternative.unwrap();
    assert_eq!(diff.played.board.played.san, "c5");
    assert_eq!(other.board.played.san, "e5");
    assert!(diff.played.witness.is_none() && other.witness.is_none());
    assert_eq!(
        diff.review.assessment,
        Assessment::Verified {
            grade: Grade::Inaccuracy,
            loss_bp: 1000
        }
    );
    assert_eq!(diff.played.run_id, diff.review.constrained.unwrap().id);
    assert_eq!(other.run_id, diff.review.root.id);
    for facts in [&diff.played, &other] {
        assert_eq!(facts.board.changes[0].id.node_id, ply.before as u64);
    }
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(current.position.fen, board.position.fen);
    assert_eq!(
        (current.revision, current.node),
        (board.revision, board.node)
    );
    println!(
        "Black c5 vs e5, {:?}; cursor {:?} revision {}",
        diff.review.assessment, current.node, current.revision
    );
}

#[tokio::test]
async fn position_diff_retains_searched_replies_from_a_fen_root() {
    let dir = tempfile::tempdir().unwrap();
    let raw = "[SetUp \"1\"]\n[FEN \"7k/8/2r1r3/8/8/1N6/8/K7 w - - 0 1\"]\n\n1.Nd4 *";
    let (db, queue) = fixture(dir.path(), raw, ENGINE).await;
    db.workspace(Some((
        0,
        BoardAction::Open {
            game: 1,
            record: None,
        },
    )))
    .await
    .unwrap();
    pass(&db, &queue, Pass::Quick, 100).await.unwrap();
    let report = db.review_report(1).await.unwrap();
    let ply = &report.plies[0];
    let diff = db
        .position_diff(1, 1, ply.after, ply.checkpoint.unwrap())
        .await
        .unwrap();
    let played = diff.played.witness.unwrap();
    let other = diff.alternative.unwrap().witness.unwrap();
    assert_eq!(played.line[1].san, "Re1+");
    assert_eq!(played.mover_material_delta, 0);
    assert_eq!(other.line[2].san, "Nxc6");
    assert_eq!(other.mover_material_delta, 5);
}

#[tokio::test]
async fn position_diff_rejects_stale_foreign_and_corrupt_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 (1.d4) c5 *", ENGINE).await;
    let board = trial(&db).await;
    pass(&db, &queue, Pass::Quick, 100).await.unwrap();
    let report = db.review_report(1).await.unwrap();
    let ply = &report.plies[1];
    let old = ply.checkpoint.unwrap();
    let read = |rev, source, node, id| db.position_diff(rev, source, node, id);
    assert_eq!(read(1, 1, ply.after, old).await.unwrap_err(), Error::Busy);
    assert_eq!(read(2, 2, ply.after, old).await.unwrap_err(), Error::Busy);
    let branch: i64 = sqlx::query_scalar("SELECT id FROM nodes WHERE uci='d2d4'")
        .fetch_one(&mut connection(dir.path()).await)
        .await
        .unwrap();
    assert_eq!(
        read(2, 1, branch, old).await.unwrap_err(),
        Error::Candidates
    );
    pass(&db, &queue, Pass::Refresh { node: ply.after }, 200)
        .await
        .unwrap();
    assert_eq!(read(2, 1, ply.after, old).await.unwrap_err(), Error::Busy);
    let latest = db.review_report(1).await.unwrap().plies[1]
        .checkpoint
        .unwrap();
    let mut conn = connection(dir.path()).await;
    for sql in [
        "UPDATE nodes SET san='d4' WHERE uci='e2e4'",
        "UPDATE engine_runs SET checksum=zeroblob(32)",
    ] {
        sqlx::query(sql).execute(&mut conn).await.unwrap();
        assert_eq!(
            read(2, 1, ply.after, latest).await.unwrap_err(),
            Error::Storage
        );
        sqlx::query("UPDATE nodes SET san='e4' WHERE uci='e2e4'")
            .execute(&mut conn)
            .await
            .unwrap();
    }
    let current = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(
        (current.revision, current.node),
        (board.revision, board.node)
    );
}

#[tokio::test]
async fn quick_deep_refresh_reopen_and_restore() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 {ignore me} (1.d4) c5 *", ENGINE).await;
    let initial = db.review_report(1).await.unwrap();
    assert_eq!(initial.plies.len(), 2);
    assert_eq!((initial.white.total, initial.black.total), (1, 1));
    assert_eq!((initial.white.verified, initial.black.verified), (0, 0));
    assert_eq!(pass(&db, &queue, Pass::Quick, 100).await, Ok(2));
    assert_eq!(pass(&db, &queue, Pass::Quick, 100).await, Ok(0));
    let deep = Pass::Deep { bookmarks: vec![] };
    assert_eq!(pass(&db, &queue, deep, 200).await, Ok(1));
    let report = db.review_report(1).await.unwrap();
    assert_eq!(report.plies[0].review.as_ref().unwrap().budget(), 100);
    let black = report.plies[1].review.as_ref().unwrap();
    assert_eq!(black.budget(), 200);
    assert_eq!(
        black.assessment,
        Assessment::Verified {
            grade: Grade::Inaccuracy,
            loss_bp: 1000
        }
    );
    let backup = db.backup().await.unwrap();
    let bookmark = Pass::Deep {
        bookmarks: vec![report.plies[0].after],
    };
    assert_eq!(pass(&db, &queue, bookmark, 200).await, Ok(1));
    let refresh = Pass::Refresh {
        node: report.plies[1].after,
    };
    assert_eq!(pass(&db, &queue, refresh, 200).await, Ok(1));
    db.close().await;
    let db = adapters::Library::open(dir.path()).await.unwrap();
    let reopened = db.review_report(1).await.unwrap();
    assert_eq!((reopened.white.verified, reopened.black.verified), (1, 1));
    assert_ne!(
        reopened.plies[1].review.as_ref().unwrap().root.id,
        black.root.id
    );
    let mut conn = connection(dir.path()).await;
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM move_reviews WHERE classifier='tempo-wdl-v1'")
            .fetch_one(&mut conn)
            .await
            .unwrap();
    assert_eq!(count, 5);
    assert!(db.restore(&backup, 1, 0).await.unwrap());
    let restored = db.review_report(1).await.unwrap();
    assert_eq!(
        restored.plies[1].review.as_ref().unwrap().root.id,
        black.root.id
    );
    assert_eq!(restored.plies[0].review.as_ref().unwrap().budget(), 100);
    sqlx::query("UPDATE move_reviews SET root_run=1 WHERE after_node=?")
        .bind(report.plies[1].after)
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(db.review_report(1).await.unwrap_err(), Error::Storage);
}

async fn connection(dir: &std::path::Path) -> sqlx::SqliteConnection {
    use sqlx::Connection;
    sqlx::SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("tempo.sqlite3")),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn incomplete_jobs_leave_verified_prefix_and_failed_refresh_preserves_it() {
    let dir = tempfile::tempdir().unwrap();
    let (db, queue) = fixture(dir.path(), "1.e4 f6 *", ENGINE).await;
    assert_eq!(
        pass(&db, &queue, Pass::Quick, 100).await,
        Err(Error::Incomplete)
    );
    let report = db.review_report(1).await.unwrap();
    assert_eq!((report.white.verified, report.black.verified), (1, 0));
    assert!(report.plies[1].review.is_none());
    let node = report.plies[0].after;
    assert!(
        pass(&db, &queue, Pass::Refresh { node }, 300)
            .await
            .is_err()
    );
    assert_eq!(
        pass(&db, &queue, Pass::Refresh { node: 1 }, 100).await,
        Err(Error::Candidates)
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        db.review_pass(1, &queue, Pass::Quick, Default::default(), 100, &cancel)
            .await,
        Err(Error::Cancelled)
    );
    let saved = db.review_report(1).await.unwrap();
    assert_eq!(
        saved.plies[0].review.as_ref().unwrap().root.id,
        report.plies[0].review.as_ref().unwrap().root.id
    );
    let mut conn = connection(dir.path()).await;
    sqlx::query("UPDATE engine_runs SET checksum=zeroblob(32)")
        .execute(&mut conn)
        .await
        .unwrap();
    assert_eq!(db.review_report(1).await.unwrap_err(), Error::Storage);
}

#[tokio::test]
async fn uncertain_moves_are_deepened_and_changed_builds_restart_quick() {
    let dir = tempfile::tempdir().unwrap();
    let script = ENGINE.replace("600 200 200", "900 0 100");
    let raw = "1.e4 c5 *";
    let (db, queue) = fixture(dir.path(), raw, &script).await;
    assert_eq!(pass(&db, &queue, Pass::Quick, 100).await, Ok(2));
    let report = db.review_report(1).await.unwrap();
    assert_eq!(report.black.verified, 0);
    assert_eq!(
        report.plies[1].review.as_ref().unwrap().assessment,
        Assessment::Uncertain
    );
    assert_eq!(
        pass(&db, &queue, Pass::Deep { bookmarks: vec![] }, 200).await,
        Ok(1)
    );
    db.close().await;
    let (db, queue) = fixture(dir.path(), raw, ENGINE).await;
    assert_eq!(pass(&db, &queue, Pass::Quick, 100).await, Ok(2));
    assert_eq!(db.review_report(1).await.unwrap().black.verified, 1);
}

#[tokio::test]
async fn missing_wdl_is_durable_but_does_not_count_as_verified() {
    let dir = tempfile::tempdir().unwrap();
    let script = ENGINE
        .replace("UCI_ShowWDL", "Other")
        .replace(" wdl $3", "");
    let (db, queue) = fixture(dir.path(), "1.e4 *", &script).await;
    assert_eq!(pass(&db, &queue, Pass::Quick, 100).await, Ok(1));
    let report = db.review_report(1).await.unwrap();
    assert_eq!(report.white.verified, 0);
    assert_eq!(
        report.plies[0].review.as_ref().unwrap().assessment,
        Assessment::Unavailable
    );
}

#[tokio::test]
async fn review_uses_pinned_comparable_runs_and_rejects_unverified_moves() {
    let dir = tempfile::tempdir().unwrap();
    let executable = dir.path().join("engine");
    fs::write(&executable, ENGINE).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let db = adapters::Library::open(dir.path()).await.unwrap();
    let installation = Installation {
        executable,
        networks: vec![],
    };
    let unpinned = Queue::start(installation.clone(), db.engine_cache(), 1, 16).unwrap();
    let queue = Queue::pinned(installation, db.engine_cache(), 1, 16)
        .await
        .unwrap();
    let cancel = CancellationToken::new();
    let mut request = Request {
        nodes: 100,
        ..Request::default()
    };
    request.line.play_uci("e2e4").unwrap();
    let priority = Priority::Background;
    assert_eq!(
        review(&unpinned, priority, request.clone(), "c7c5", &cancel)
            .await
            .unwrap_err(),
        Error::Executable
    );
    assert_eq!(
        review(&queue, priority, request.clone(), "e7e4", &cancel)
            .await
            .unwrap_err(),
        Error::Candidates
    );
    let mut restricted = request.clone();
    restricted.candidates.push("c7c5".into());
    assert_eq!(
        review(&queue, priority, restricted, "c7c5", &cancel)
            .await
            .unwrap_err(),
        Error::Candidates
    );
    assert_eq!(
        review(&queue, priority, request.clone(), "f7f6", &cancel)
            .await
            .unwrap_err(),
        Error::Incomplete
    );
    for width in [1, 2] {
        request.settings.multipv = width;
        let result = review(&queue, priority, request.clone(), "c7c5", &cancel)
            .await
            .unwrap();
        assert_eq!(result.constrained.is_some(), width == 1);
        assert_eq!(result.played_index, (width - 1) as usize);
        assert!(!result.forced);
        assert_eq!(
            result.assessment,
            Assessment::Verified {
                grade: Grade::Inaccuracy,
                loss_bp: 1000
            }
        );
        assert_eq!(
            result.before,
            WhiteSample {
                score: Score::Mate(-4),
                expectation_bp: Some(2000)
            }
        );
        assert_eq!(
            result.after,
            Some(WhiteSample {
                score: Score::Centipawns(-12),
                expectation_bp: Some(4500)
            })
        );
    }
    request.settings.multipv = 1;
    request.line =
        GameLine::new(PositionSnapshot::from_fen("8/8/8/8/8/8/r1k5/K7 w - - 0 1").unwrap());
    let result = review(&queue, priority, request, "a1a2", &cancel)
        .await
        .unwrap();
    assert!(result.forced);
    assert_eq!(
        result.assessment,
        Assessment::Verified {
            grade: Grade::Best,
            loss_bp: 0
        }
    );
    assert!(result.after.is_none());
    assert!(result.resulting.is_none());
}
