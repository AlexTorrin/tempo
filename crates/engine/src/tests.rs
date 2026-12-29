use super::*;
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
