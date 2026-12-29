#![cfg(unix)]

use analysis::{Assessment, Grade, WhiteSample, review};
use chess_core::{GameLine, PositionSnapshot};
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request, Score};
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
row() {
    echo "info depth 5 multipv $1 score $2 wdl $3 nodes 100 pv $4"
}
case "$width $position $go" in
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
