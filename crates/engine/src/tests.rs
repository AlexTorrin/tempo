use super::*;
use chess_core::{GameLine, PositionSnapshot};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
use tokio::sync::Mutex;

// A concurrent fork can briefly inherit another fixture's writable script
// descriptor, causing Linux to reject its exec with ETXTBSY.
static PROCESS_TEST: Mutex<()> = Mutex::const_new(());

const HELLO: &str = r#"
read -r line
test "$line" = uci
echo 'id name Stockfish test'
echo 'option name Clear Hash type button'
echo 'option name Hash type spin default 16 min 1 max 64'
echo 'option name Threads type spin default 1 min 1 max 4'
echo 'option name MultiPV type spin default 1 min 1 max 3'
echo uciok
"#;

const READY: &str = r#"
for command in 'setoption name Threads value 2' 'setoption name Hash value 32' 'setoption name MultiPV value 3' isready
do
    read -r line
    test "$line" = "$command"
done
echo 'info string setup complete'
echo readyok
read -r line
test "$line" = quit
"#;

const SETTINGS: Settings = Settings {
    threads: 2,
    hash_mib: 32,
    multipv: 3,
};

struct Fixture(tempfile::TempDir, PathBuf);

impl Fixture {
    fn new(body: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engine ; exit 1");
        fs::write(
            &path,
            format!("#!/bin/sh\nset -eu\necho $$ >> \"$0.log\"\n{body}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self(dir, path)
    }

    fn launches(&self) -> usize {
        fs::read_to_string(self.0.path().join("engine ; exit 1.log"))
            .unwrap()
            .lines()
            .count()
    }
}

#[tokio::test]
async fn negotiates_only_known_options_and_recovers_once() {
    let _guard = PROCESS_TEST.lock().await;
    let engine = Fixture::new(&format!(
        r#"
if [ ! -f "$0.once" ]; then
    touch "$0.once"
    exit 7
fi
{HELLO}
{READY}"#
    ));
    let result = probe(&engine.1, SETTINGS).await.unwrap();
    assert_eq!(result.name, "Stockfish test");
    assert_eq!(result.settings, SETTINGS);
    assert_eq!(result.attempts, 2);
    assert_eq!(engine.launches(), 2);
}

#[tokio::test]
async fn rejects_paths_and_local_limits_before_launch() {
    let _guard = PROCESS_TEST.lock().await;
    let engine = Fixture::new("exit 7");
    for path in [
        Path::new("stockfish"),
        engine.0.path(),
        &engine.0.path().join("missing"),
    ] {
        assert_eq!(probe(path, SETTINGS).await, Err(Error::Executable));
    }
    for settings in [
        Settings {
            threads: 0,
            ..SETTINGS
        },
        Settings {
            hash_mib: 513,
            ..SETTINGS
        },
        Settings {
            multipv: 9,
            ..SETTINGS
        },
    ] {
        assert_eq!(probe(&engine.1, settings).await, Err(Error::Limits));
    }
    assert_eq!(fs::read_dir(engine.0.path()).unwrap().count(), 1);
    fs::set_permissions(&engine.1, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(probe(&engine.1, SETTINGS).await, Err(Error::Executable));
}

#[tokio::test]
async fn incompatible_engines_never_report_readiness() {
    let _guard = PROCESS_TEST.lock().await;
    for body in [
        HELLO.replace("Stockfish", "Other"),
        HELLO.replace("MultiPV", "Other"),
        HELLO.replace("max 64", "max 16"),
    ] {
        let engine = Fixture::new(&format!("{body}\nwhile read -r line; do :; done"));
        assert_eq!(probe(&engine.1, SETTINGS).await, Err(Error::Unsupported));
        assert_eq!(engine.launches(), 1);
    }
}

#[tokio::test]
async fn rejects_stale_and_malformed_output_without_retry() {
    let _guard = PROCESS_TEST.lock().await;
    for body in [
        "echo readyok".to_owned(),
        format!(
            "{HELLO}\nwhile read -r line; do\nif [ \"$line\" = isready ]; then echo bestmove e2e4; fi\ndone"
        ),
        HELLO.replace("max 64", "max ?"),
        HELLO.replace("Clear Hash type button", "UCI_ShowWDL type spin default 1"),
        HELLO.replace(
            "Clear Hash type button",
            "Hash type spin default 1 min 1 max 64",
        ),
        format!("echo {}", "x".repeat(8193)),
        "echo banner\n".repeat(513),
    ] {
        let engine = Fixture::new(&format!("{body}\nwhile read -r line; do :; done"));
        assert_eq!(probe(&engine.1, SETTINGS).await, Err(Error::Protocol));
        assert_eq!(engine.launches(), 1);
    }
}

#[tokio::test]
async fn nonzero_exit_even_after_ready_is_a_failed_probe() {
    let _guard = PROCESS_TEST.lock().await;
    let engine = Fixture::new(&format!("{HELLO}{READY}\nexit 2"));
    assert_eq!(probe(&engine.1, SETTINGS).await, Err(Error::Exit));
    assert_eq!(engine.launches(), 2);
}

#[tokio::test]
async fn deadline_includes_shutdown_and_caps_restarts() {
    let _guard = PROCESS_TEST.lock().await;
    for phase in ["", HELLO, &format!("{HELLO}{READY}")] {
        let engine = Fixture::new(&format!("{phase}\nexec sleep 30"));
        let result = supervise(&engine.1, SETTINGS, Duration::from_millis(250)).await;
        assert_eq!(result, Err(Error::Timeout));
        assert_eq!(engine.launches(), 2);
    }
}

const START: &str = r#"
read -r line
test "$line" = 'position fen rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1 moves e2e4'
read -r line
test "$line" = 'go nodes 5000 searchmoves e7e5 c7c5'
"#;
const PAIR: &str = "info depth 5 multipv 1 score cp -23 nodes 200 pv e7e5 g1f3
info depth 5 multipv 2 score mate -4 nodes 200 pv c7c5";
const MOVES: &[&str] = &["e7e5", "c7c5"];

fn fixture(body: &str) -> Fixture {
    let setup = READY.split("echo readyok").next().unwrap();
    Fixture::new(&format!(
        "{HELLO}{setup}echo readyok\n{START}\n{body}\nread -r line\ntest \"$line\" = quit"
    ))
}

fn after_e4() -> GameLine {
    let mut line = GameLine::default();
    line.play_san("e4").unwrap();
    line
}

async fn transcript(text: &str) -> Result<Evidence, Error> {
    let engine = fixture(&format!("echo '{text}'"));
    search(
        &engine.1,
        SETTINGS,
        &after_e4(),
        5000,
        MOVES,
        &CancellationToken::new(),
    )
    .await
}

#[tokio::test]
async fn exact_black_lines_survive_incomplete_or_bound_updates() {
    let _guard = PROCESS_TEST.lock().await;
    for tail in [
        "info depth 6 multipv 1 score mate 2 nodes 300 pv e7e5",
        "info depth 6 multipv 1 score cp 2 upperbound nodes 5000 pv e7e5\ninfo depth 5 multipv 2 score cp -30 nodes 5000 pv c7c5",
    ] {
        let result = transcript(&format!("{PAIR}\n{tail}\nbestmove e7e5 ponder g1f3"))
            .await
            .unwrap();
        assert!(!result.white_to_move);
        assert!(!result.engine.show_wdl);
        assert!(result.iteration.lines.iter().all(|line| line.wdl.is_none()));
        assert_eq!(result.iteration.depth, 5);
        assert_eq!(result.iteration.nodes, 200);
        assert_eq!(result.iteration.lines[0].score, Score::Centipawns(-23));
        assert_eq!(result.iteration.lines[1].score, Score::Mate(-4));
        assert_eq!(result.iteration.lines[0].moves, ["e7e5", "g1f3"]);
    }
}

async fn wdl_transcript(text: &str) -> Result<Evidence, Error> {
    let hello = HELLO.replace(
        "Clear Hash type button",
        "UCI_ShowWDL type check default false",
    );
    let setup = READY
        .split("echo readyok")
        .next()
        .unwrap()
        .replace("isready", "'setoption name UCI_ShowWDL value true' isready");
    let engine = Fixture::new(&format!(
        "{hello}{setup}echo readyok\n{START}\necho '{text}\nbestmove e7e5'\nread -r line\ntest \"$line\" = quit"
    ));
    search(
        &engine.1,
        SETTINGS,
        &after_e4(),
        5000,
        MOVES,
        &CancellationToken::new(),
    )
    .await
}

const WDL_PAIR: &str = "info depth 5 multipv 1 score cp -23 wdl 15 901 84 nodes 200 pv e7e5 g1f3
info depth 5 multipv 2 score mate -4 wdl 0 0 1000 nodes 200 pv c7c5";

#[tokio::test]
async fn keeps_exact_black_expectation_and_ignores_bounds_after_wdl() {
    let _guard = PROCESS_TEST.lock().await;
    let bound = WDL_PAIR
        .replace("depth 5", "depth 6")
        .replace("15 901 84", "1000 0 0 lowerbound");
    let result = wdl_transcript(&format!("{WDL_PAIR}\n{bound}"))
        .await
        .unwrap();
    assert!(result.engine.show_wdl);
    assert!(!result.white_to_move);
    assert_eq!(result.iteration.depth, 5);
    let lines = result.iteration.lines;
    assert_eq!(lines[0].wdl.unwrap().counts(), [15, 901, 84]);
    assert_eq!(lines[0].wdl.unwrap().expectation_basis_points(), 4655);
    assert_eq!(lines[1].wdl.unwrap().expectation_basis_points(), 0);
    assert_eq!(lines[1].score, Score::Mate(-4));
    assert_eq!(wdl_transcript(&bound).await, Err(Error::Incomplete));
}

#[tokio::test]
async fn rejects_inconsistent_and_malformed_wdl() {
    let _guard = PROCESS_TEST.lock().await;
    assert_eq!(
        transcript(&format!("{WDL_PAIR}\nbestmove e7e5")).await,
        Err(Error::Protocol)
    );
    for bad in [
        "",
        "wdl 0 0",
        "wdl -1 1 1000",
        "wdl 65535 1 1000",
        "wdl 0 999 0",
        "wdl 1000 0 0 wdl 0 0 1000",
    ] {
        assert_eq!(
            wdl_transcript(&WDL_PAIR.replace("wdl 15 901 84", bad)).await,
            Err(Error::Protocol),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn missing_or_stale_lines_never_supply_evidence() {
    let _guard = PROCESS_TEST.lock().await;
    for text in [
        String::new(),
        PAIR.lines().next().unwrap().to_owned(),
        PAIR.replace("depth 5 multipv 2", "depth 4 multipv 2"),
        PAIR.replace("-23", "-23 lowerbound"),
    ] {
        assert_eq!(
            transcript(&format!("{text}\nbestmove e7e5")).await,
            Err(Error::Incomplete)
        );
    }
    for text in [
        PAIR.replace("g1f3", "g1g4"),
        PAIR.replace("c7c5", "c7c6"),
        PAIR.replace("c7c5", "e7e5"),
        PAIR.replace("multipv 2", "multipv 3"),
        PAIR.replace("-4 nodes 200", "-4 nodes 100"),
        PAIR.replace("mate -4", "mate 0"),
        PAIR.replace("cp -23", "cp ?"),
        format!("{PAIR}\nbestmove c7c5"),
        format!("{PAIR}\nbestmove e7e5 ponder e7e6"),
        format!("{PAIR}\nbestmove e7e5"),
    ] {
        assert_eq!(
            transcript(&format!("{text}\nbestmove e7e5")).await,
            Err(Error::Protocol),
            "{text}"
        );
    }
}

#[tokio::test]
async fn unrestricted_study_preserves_fen_and_replays_promotion() {
    let _guard = PROCESS_TEST.lock().await;
    let fen = "7k/4P3/8/8/8/8/8/7K w - - 17 42";
    let line = GameLine::new(PositionSnapshot::from_fen(fen).unwrap());
    let setup = READY
        .split("echo readyok")
        .next()
        .unwrap()
        .replace("MultiPV value 3", "MultiPV value 1");
    let engine = Fixture::new(&format!(
        r#"{HELLO}{setup}echo readyok
read -r line
test "$line" = 'position fen {fen}'
read -r line
test "$line" = 'go nodes 5000'
echo 'info depth 3 multipv 1 score cp 600 nodes 230 pv e7e8q h8g7'
echo 'bestmove e7e8q'
read -r line
test "$line" = quit"#
    ));
    let settings = Settings {
        multipv: 1,
        ..SETTINGS
    };
    let result = search(
        &engine.1,
        settings,
        &line,
        5000,
        &[],
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(result.white_to_move);
    assert_eq!(result.iteration.lines[0].moves, ["e7e8q", "h8g7"]);
    assert_eq!(line.current().fen(), fen);
}

#[test]
fn terminal_nodes_and_invalid_requests_do_not_start_searches() {
    for fen in [
        "7k/6Q1/6K1/8/8/8/8/8 b - - 0 42",
        "7k/5Q2/6K1/8/8/8/8/8 b - - 0 42",
        "7k/8/8/8/8/8/8/7K w - - 0 1",
        "7k/8/8/8/8/8/8/R6K w - - 150 100",
    ] {
        let line = GameLine::new(PositionSnapshot::from_fen(fen).unwrap());
        assert!(matches!(Job::new(&line, 10, &[], 1), Err(Error::Terminal)));
    }
    let mut line = GameLine::default();
    for cycle in 1..=4 {
        for m in ["Nf3", "Nf6", "Ng1", "Ng8"] {
            line.play_san(m).unwrap();
        }
        assert_eq!(line.is_terminal(), cycle == 4);
    }
    let line = after_e4();
    for nodes in [0, 100_000_001] {
        assert!(matches!(Job::new(&line, nodes, &[], 1), Err(Error::Limits)));
    }
    for moves in [
        &["e7e5", "e7e5"],
        &["e7e5", "e2e4"],
        &["e7e5", "c7c5\nquit"],
    ] {
        assert!(matches!(
            Job::new(&line, 1, moves, 1),
            Err(Error::Candidates)
        ));
    }
}

const STOP: &str = r#"
echo searching > "$0.state"
read -r line
test "$line" = stop
echo 'info string stopped'
echo 'bestmove e7e5'
read -r line
test "$line" = quit
echo drained >> "$0.state"
exit 0
"#;

#[tokio::test]
async fn cancellation_stops_and_drains_without_retry() {
    let _guard = PROCESS_TEST.lock().await;
    let engine = fixture(&format!("echo '{PAIR}'\n{STOP}"));
    let state = engine.1.with_extension("state");
    let token = CancellationToken::new();
    let line = after_e4();
    let (result, ()) = tokio::join!(
        search(&engine.1, SETTINGS, &line, 5000, MOVES, &token),
        async {
            timeout(Duration::from_secs(3), async {
                while !state.exists() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            token.cancel();
        }
    );
    assert_eq!(result, Err(Error::Cancelled));
    assert_eq!(fs::read_to_string(state).unwrap(), "searching\ndrained\n");
    assert_eq!(engine.launches(), 1);
}

#[tokio::test]
async fn timeout_drains_and_crash_discards_in_flight_lines() {
    let _guard = PROCESS_TEST.lock().await;
    let line = after_e4();
    let mut job = Job::new(&line, 5000, MOVES, 3).unwrap();
    job.deadline = Duration::from_millis(250);
    for (body, error) in [(STOP, Error::Timeout), ("exit 7", Error::Exit)] {
        let engine = fixture(&format!("echo '{PAIR}'\n{body}"));
        let result = run(
            &engine.1,
            SETTINGS,
            Duration::from_secs(3),
            Some(&job),
            &CancellationToken::new(),
        )
        .await;
        if error == Error::Timeout {
            assert!(
                fs::read_to_string(engine.1.with_extension("state"))
                    .unwrap()
                    .ends_with("drained\n")
            );
        }
        assert_eq!(result, Err(error));
        assert_eq!(engine.launches(), 2);
    }
}
