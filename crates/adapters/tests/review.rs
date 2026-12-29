#![cfg(unix)]

use analysis::{Assessment, Grade, Pass, WhiteSample, review};
use chess_core::{GameLine, PositionSnapshot};
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request, Score};
use game_library::{Format, Import, LibraryStore};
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
    let queue = Queue::pinned(
        Installation {
            executable,
            networks: vec![],
        },
        db.engine_cache(),
        1,
        16,
    )
    .await
    .unwrap();
    (db, queue)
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
