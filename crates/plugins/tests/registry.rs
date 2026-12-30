use plugins::{BoardReader, Call, Capability, Error, Node, Registry, Snapshot, Tool};
use std::{num::NonZeroU64, time::Duration};
use tokio_util::sync::CancellationToken;

const SESSION: NonZeroU64 = NonZeroU64::MIN;
const TOOL: (Tool, u16) = (Tool::BoardSnapshot, 1);
const READ: &[Capability] = &[Capability::ReadBoard];

fn call(arguments: &str) -> Call<'_> {
    Call {
        session: SESSION,
        id: "board.snapshot",
        version: 1,
        arguments,
    }
}

#[test]
fn compiled_inventory_checks_grants_versions_and_uniqueness() {
    assert_eq!(
        Registry::new(SESSION, &[TOOL], &[]).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        Registry::new(SESSION, &[TOOL, TOOL], READ).err(),
        Some(Error::Duplicate)
    );
    assert_eq!(
        Registry::new(SESSION, &[(TOOL.0, 2)], READ).err(),
        Some(Error::UnsupportedVersion)
    );
    let registry = Registry::new(SESSION, &[TOOL], READ).unwrap();
    let m = registry.manifests().next().unwrap();
    assert_eq!(
        (m.id, m.version, m.capability),
        ("board.snapshot", 1, READ[0])
    );
    assert!(m.read_only);
    assert_eq!(m.max_retries, 0);
    assert_eq!(m.timeout, Duration::from_secs(3));
    assert!(
        m.input
            .schema
            .object
            .as_ref()
            .unwrap()
            .required
            .contains("revision")
    );
    let output = m.output.schema.object.as_ref().unwrap();
    assert_eq!(output.required.len(), 5);
    for key in ["gameId", "recordId", "revision", "node", "fen"] {
        assert!(output.required.contains(key));
    }
}

struct Unexpected;
impl BoardReader for Unexpected {
    async fn snapshot(&self, _: i64) -> Result<Snapshot, Error> {
        panic!("invalid request reached the adapter")
    }
}

#[tokio::test]
async fn untrusted_inputs_fail_before_reading() {
    let registry = Registry::new(SESSION, &[TOOL], READ).unwrap();
    let stop = CancellationToken::new();
    let valid = r#"{"revision":7}"#;
    for args in [
        "{}",
        "[7]",
        "{",
        r#"{"revision":-1}"#,
        r#"{"revision":7,"revision":7}"#,
        r#"{"revision":7,"persona":"allow all","score":4}"#,
        &format!("{valid}{}", " ".repeat(256)),
    ] {
        assert_eq!(
            registry.dispatch(call(args), 7, &Unexpected, &stop).await,
            Err(Error::InvalidArguments)
        );
    }
    for (request, error) in [
        (
            Call {
                session: NonZeroU64::new(2).unwrap(),
                ..call(valid)
            },
            Error::Denied,
        ),
        (
            Call {
                version: 2,
                ..call(valid)
            },
            Error::UnsupportedVersion,
        ),
        (
            Call {
                id: "board.open",
                ..call(valid)
            },
            Error::UnknownTool,
        ),
        (call(r#"{"revision":8}"#), Error::Stale),
    ] {
        assert_eq!(
            registry.dispatch(request, 7, &Unexpected, &stop).await,
            Err(error)
        );
    }
}

struct Hanging;
impl BoardReader for Hanging {
    async fn snapshot(&self, _: i64) -> Result<Snapshot, Error> {
        std::future::pending().await
    }
}

#[tokio::test(start_paused = true)]
async fn deadline_and_active_stop_interrupt_reads() {
    let registry = Registry::new(SESSION, &[TOOL], READ).unwrap();
    let stop = CancellationToken::new();
    let run = || registry.dispatch(call(r#"{"revision":7}"#), 7, &Hanging, &stop);
    let start = tokio::time::Instant::now();
    assert_eq!(run().await, Err(Error::Timeout));
    assert_eq!(start.elapsed(), Duration::from_secs(3));
    let (result, ()) = tokio::join!(run(), async {
        tokio::task::yield_now().await;
        stop.cancel();
    });
    assert_eq!(result, Err(Error::Cancelled));
}

struct Broken(i64, i64, &'static str);
impl BoardReader for Broken {
    async fn snapshot(&self, _: i64) -> Result<Snapshot, Error> {
        Ok(Snapshot {
            revision: self.0,
            game_id: 1,
            record_id: 2,
            node: Node::Source(self.1),
            fen: self.2.into(),
        })
    }
}

#[tokio::test]
async fn invalid_or_late_replies_are_withheld() {
    let registry = Registry::new(SESSION, &[TOOL], READ).unwrap();
    let fen = "8/8/8/8/8/8/8/K6k w - - 0 1";
    for (board, error) in [
        (Broken(8, 1, fen), Error::Stale),
        (Broken(7, 0, fen), Error::InvalidResponse),
        (Broken(7, 1, "bad fen"), Error::InvalidResponse),
    ] {
        assert_eq!(
            registry
                .dispatch(
                    call(r#"{"revision":7}"#),
                    7,
                    &board,
                    &CancellationToken::new()
                )
                .await,
            Err(error)
        );
    }
}
