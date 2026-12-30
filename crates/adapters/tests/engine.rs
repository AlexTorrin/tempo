#![cfg(unix)]
#[path = "engine/coach.rs"]
mod coach;
#[path = "engine/preview.rs"]
mod preview;
use adapters::Library;
use chess_core::GameLine;
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request, Run};
use sha2::{Digest, Sha256};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::time::{sleep, timeout};

// Prevent another fork from inheriting a writable script descriptor (ETXTBSY).
static PROCESS_TEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const SCRIPT: &str = r#"#!/bin/sh
set -eu
cd "$(dirname "$0")"
echo start >> events
read -r line
test "$line" = uci
echo 'id name Stockfish integration'
echo 'option name Hash type spin default 16 min 1 max 64'
echo 'option name Threads type spin default 1 min 1 max 4'
echo 'option name MultiPV type spin default 1 min 1 max 3'
echo 'option name UCI_ShowWDL type check default false'
echo uciok
while read -r line; do
 case "$line" in
    isready) echo readyok ;;
    'go nodes 500') echo running >> events ;;
    'go nodes 501') exit 1 ;;
    'go nodes 502') echo 'info depth 3 multipv 1 score cp 10 wdl 50 920 30 nodes 502 pv e2e5'
                    echo 'bestmove e2e5' ;;
    go*) echo 'info depth 3 multipv 1 score cp 10 wdl 50 920 30 nodes 99 pv e2e4 e7e5'
         echo 'bestmove e2e4' ;;
    stop) echo stop >> events; echo 'bestmove e2e4' ;;
    quit) echo quit >> events; exit 0 ;;
 esac
done
"#;

fn install(dir: &Path) -> Installation {
    let executable = dir.join("stockfish");
    let network = dir.join("weights");
    fs::write(&network, "normal").unwrap();
    fs::write(&executable, SCRIPT).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    Installation {
        executable,
        networks: vec![network],
    }
}

fn request(nodes: u64) -> Request {
    Request {
        nodes,
        ..Request::default()
    }
}

async fn run(queue: &Queue, request: Request) -> Result<Run, Error> {
    queue
        .submit(Priority::Interactive, request, &CancellationToken::new())
        .await
}

async fn count(dir: &Path) -> i64 {
    let db = sqlx::SqlitePool::connect(dir.join("tempo.sqlite3").to_str().unwrap())
        .await
        .unwrap();
    sqlx::query_scalar("SELECT count(*) FROM engine_runs")
        .fetch_one(&db)
        .await
        .unwrap()
}

#[tokio::test]
async fn preemption_reaps_before_handoff_and_rejects_failures() {
    let _guard = PROCESS_TEST.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let db = Library::open(dir).await.unwrap();
    let queue = Queue::start(install(dir), db.engine_cache(), 1, 16).unwrap();
    for (threads, hash) in [(2, 16), (1, 17)] {
        let mut job = request(100);
        job.settings.threads = threads;
        job.settings.hash_mib = hash;
        assert_eq!(run(&queue, job).await.unwrap_err(), Error::Limits);
    }
    let events = dir.join("events");
    let cancel = CancellationToken::new();
    let background = queue.submit(Priority::Background, request(500), &cancel);
    let interactive = async {
        while !fs::read_to_string(&events)
            .unwrap_or_default()
            .contains("running")
        {
            sleep(Duration::from_millis(5)).await;
        }
        run(&queue, request(100)).await.unwrap()
    };
    let (aborted, completed) = timeout(Duration::from_secs(5), async {
        tokio::join!(background, interactive)
    })
    .await
    .unwrap();
    assert_eq!(aborted.unwrap_err(), Error::Cancelled);
    assert!(!completed.cached);
    assert_eq!(
        fs::read_to_string(events).unwrap(),
        "start\nrunning\nstop\nquit\nstart\nquit\n"
    );
    assert_eq!(run(&queue, request(501)).await.unwrap_err(), Error::Exit);
    assert_eq!(
        run(&queue, request(502)).await.unwrap_err(),
        Error::Protocol
    );
    assert_eq!(count(dir).await, 1);
}

#[tokio::test]
async fn cache_survives_restart_and_restore_and_retains_prior_runs() {
    let _guard = PROCESS_TEST.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let files = install(dir);
    let db = Library::open(dir).await.unwrap();
    let queue = Queue::start(files.clone(), db.engine_cache(), 1, 16).unwrap();
    let first = run(&queue, request(100)).await.unwrap();
    let backup = db.backup().await.unwrap();
    drop(queue);
    db.close().await;
    let db = Library::open(dir).await.unwrap();
    let queue = Queue::start(files, db.engine_cache(), 1, 16).unwrap();
    let hit = run(&queue, request(100)).await.unwrap();
    assert!(hit.cached);
    assert_eq!(hit.id, first.id);
    assert_eq!(hit.evidence, first.evidence);
    assert_eq!(
        hit.evidence.iteration.lines[0].wdl.unwrap().counts(),
        [50, 920, 30]
    );
    assert_eq!(
        fs::read_to_string(dir.join("events")).unwrap(),
        "start\nquit\n"
    );
    let refreshed = run(
        &queue,
        Request {
            refresh: true,
            ..request(100)
        },
    )
    .await
    .unwrap();
    assert_ne!(first.id, refreshed.id);
    assert_eq!(run(&queue, request(100)).await.unwrap().id, refreshed.id);
    assert_eq!(count(dir).await, 2);
    assert!(db.restore(&backup, 0, 0).await.unwrap());
    assert_eq!(run(&queue, request(100)).await.unwrap().id, first.id);
    assert_eq!(count(dir).await, 1);
}

#[tokio::test]
async fn identity_includes_history_constraints_limits_binary_and_network() {
    let _guard = PROCESS_TEST.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let db = Library::open(dir).await.unwrap();
    let files = install(dir);
    let queue = Queue::start(files.clone(), db.engine_cache(), 2, 32).unwrap();
    let mut repeated = request(100);
    for m in ["Nf3", "Nf6", "Ng1", "Ng8"] {
        repeated.line.play_san(m).unwrap();
    }
    let study = Request {
        line: GameLine::new(repeated.line.current().clone()),
        ..request(100)
    };
    let mut constrained = request(100);
    constrained.candidates.push("e2e4".into());
    let mut multiple = constrained.clone();
    multiple.settings.multipv = 2;
    let mut threaded = request(100);
    threaded.settings.threads = 2;
    let mut larger = request(100);
    larger.settings.hash_mib = 32;
    for job in [
        request(100),
        request(101),
        repeated,
        study,
        constrained,
        multiple,
        threaded,
        larger,
    ] {
        assert!(!run(&queue, job).await.unwrap().cached);
    }
    fs::write(&files.networks[0], "changed").unwrap();
    assert!(!run(&queue, request(100)).await.unwrap().cached);
    fs::write(&files.executable, format!("{SCRIPT}\n# new build")).unwrap();
    assert!(!run(&queue, request(100)).await.unwrap().cached);
    assert_eq!(count(dir).await, 10);
}

#[tokio::test]
async fn corrupted_incompatible_and_illegal_rows_are_misses() {
    let _guard = PROCESS_TEST.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let db = Library::open(dir).await.unwrap();
    let queue = Queue::start(install(dir), db.engine_cache(), 1, 16).unwrap();
    let pool = sqlx::SqlitePool::connect(dir.join("tempo.sqlite3").to_str().unwrap())
        .await
        .unwrap();
    let first = run(&queue, request(100)).await.unwrap();
    sqlx::query("UPDATE engine_runs SET checksum=zeroblob(32)")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!run(&queue, request(100)).await.unwrap().cached);
    let (key, value): (String, String) =
        sqlx::query_as("SELECT compatibility,evidence FROM engine_runs WHERE id=?")
            .bind(first.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    for (changed, payload) in [
        (key.clone(), value.replace("e2e4", "e2e5")),
        (key.clone(), value.replace("[50,920,30]", "[50,921,30]")),
        (key.clone(), value.replace("[50,920,30]", "null")),
        (
            key.replace("stockfish-exact-v2", "stockfish-exact-v1"),
            value.clone(),
        ),
    ] {
        let digest = Sha256::new()
            .chain_update(&changed)
            .chain_update([0])
            .chain_update(&payload)
            .finalize()
            .to_vec();
        sqlx::query("UPDATE engine_runs SET compatibility=?,evidence=?,checksum=? WHERE id=(SELECT max(id) FROM engine_runs)")
            .bind(changed).bind(payload).bind(digest).execute(&pool).await.unwrap();
        assert!(!run(&queue, request(100)).await.unwrap().cached);
    }
    db.close().await;
    assert_eq!(run(&queue, request(100)).await.unwrap_err(), Error::Storage);
}
