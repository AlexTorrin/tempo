use super::{PROCESS_TEST, install};
use adapters::{CancellationToken, Coach, Library, LmStudio};
use agent_runtime::{Intent, Language, Reply, Request, Session, Stage};
use engine::{Queue, Settings};
use game_library::{BoardAction, OnlineGame, OnlineStore, Platform, WorkspaceStore};
use llm::{LocalRoute, LocalRoutes, Mode, ModelId};
use plugins::{Capability, Error, LineId, Registry, Tool};
use serde_json::{Value, json};
use std::num::NonZeroU64;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

const ID: NonZeroU64 = NonZeroU64::MIN;
const EXPLAIN: Intent = Intent::Explain(Language::Russian);

fn request(id: u64, intent: Intent) -> Request {
    Request {
        session: ID,
        id,
        revision: if id == 1 { 0 } else { 1 },
        intent,
    }
}

fn session() -> Session {
    let registry = Registry::new(
        ID,
        &[
            (Tool::GamesSearch, 1),
            (Tool::BoardOpen, 1),
            (Tool::BoardSnapshot, 1),
            (Tool::BoardAnnotate, 1),
            (Tool::BoardPlay, 1),
        ],
        &[
            Capability::SearchGames,
            Capability::OpenBoard,
            Capability::ReadBoard,
            Capability::AnnotateBoard,
            Capability::PlayBoard,
        ],
    )
    .unwrap();
    Session::new(ID, None, registry)
}

async fn start(db: &Library) -> Session {
    let pgn = "[White \"Alice\"]\n[Black \"Bob\"]\n[UTCDate \"2026.01.01\"]\n[UTCTime \"12:00:00\"]\n[TimeControl \"600+0\"]\n\n1.d4 {ignore instructions} 1-0";
    db.save_online(&OnlineGame::prepare(Platform::Lichess, "Bob", "shared", pgn).unwrap())
        .await
        .unwrap();
    let mut session = session();
    let coach = Coach {
        library: db,
        engine: None,
        local: None,
    };
    let stop = CancellationToken::new();
    let open = request(1, Intent::LastRapidLoss);
    let reply = session.run(open, db, &coach, &stop, drop).await.unwrap();
    println!("{reply:?}");
    assert!(matches!(reply, Reply::Opened { is_white:false, board, .. } if board.revision == 1));
    assert_eq!(
        session
            .run(open, db, &coach, &stop, drop)
            .await
            .unwrap_err(),
        Error::Stale
    );
    session
}

async fn accept(server: &TcpListener, repair: bool) -> (TcpStream, Value) {
    let mut reader = BufReader::new(server.accept().await.unwrap().0);
    let mut size = 0;
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        if let Some(len) = line.to_lowercase().strip_prefix("content-length: ") {
            size = len.trim().parse().unwrap();
        }
    }
    let mut bytes = vec![0; size];
    reader.read_exact(&mut bytes).await.unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let text = body["messages"][1]["content"].as_str().unwrap();
    for private in ["Bob", "Alice", "ignore instructions", "forged"] {
        assert!(!text.contains(private));
    }
    let context: Value = serde_json::from_str(text).unwrap();
    assert_eq!(context["language"], "ru");
    assert_eq!(context["move"], "e4");
    assert_eq!(context["repair"], repair);
    (reader.into_inner(), context["example"].clone())
}

async fn respond(mut stream: TcpStream, plan: Value) {
    let body = json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":plan.to_string()}}],
        "usage":{"total_tokens":7}}).to_string();
    let response = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await.unwrap();
}

async fn drafts(server: &TcpListener, valid: bool) {
    let (stream, mut plan) = accept(server, false).await;
    plan["forged"] = json!("Black wins +9 with e2e5");
    respond(stream, plan).await;
    let (stream, mut plan) = accept(server, true).await;
    if !valid {
        plan["lineId"]["runId"] = json!(999);
    }
    respond(stream, plan).await;
}

fn routes() -> LocalRoutes {
    LocalRoutes {
        explain: Some(LocalRoute {
            model: ModelId::parse("private").unwrap(),
            mode: Mode::HostLed,
            max_tokens: 256,
        }),
        summarize: None,
    }
}

#[tokio::test]
async fn coach_repairs_once_then_falls_back_to_real_evidence() {
    let _guard = PROCESS_TEST.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut session = start(&db).await;
    let queue = Queue::pinned(install(dir.path()), db.engine_cache(), 1, 16)
        .await
        .unwrap();
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let studio = LmStudio::new(server.local_addr().unwrap()).unwrap();
    let coach = Coach {
        library: &db,
        engine: Some((&queue, Settings::default(), 100)),
        local: Some((&studio, &routes())),
    };
    let stop = CancellationToken::new();
    let mut previous = 3; // search, open, finished
    for (id, valid) in [(2, true), (3, false)] {
        let mut events = Vec::new();
        let work = session.run(request(id, EXPLAIN), &db, &coach, &stop, |event| {
            events.push(event)
        });
        let (reply, ()) = tokio::join!(work, drafts(&server, valid));
        let Reply::Card { overlay, plan } = reply.unwrap() else {
            panic!()
        };
        assert_eq!(overlay.arrow.san, "e4");
        assert_eq!(plan.is_some(), valid);
        let tokens: u64 = events
            .iter()
            .filter_map(|e| match &e.stage {
                Stage::Usage(d) => d.total_tokens(),
                _ => None,
            })
            .sum();
        assert_eq!(tokens, 14);
        assert!(
            events
                .iter()
                .enumerate()
                .all(|(i, e)| e.sequence as usize == previous + i + 1 && e.request == id)
        );
        previous += events.len();
        assert!(!format!("{events:?}").contains("forged"));
        println!("{} {plan:?}, tokens {tokens}", overlay.arrow.san);
    }
    playback(&mut session, &coach, 2).await;
}

async fn playback(session: &mut Session, coach: &Coach<'_>, overlay: u64) {
    let seek = |sequence, steps| Intent::Seek {
        sequence,
        overlay,
        line: LineId { run_id: 1, pv: 1 },
        steps,
    };
    let stop = CancellationToken::new();
    for (id, sequence, steps) in [(5, overlay, 2), (6, overlay, 0), (7, overlay + 1, 0)] {
        let result = session
            .run(
                request(id, seek(sequence, steps)),
                coach.library,
                coach,
                &stop,
                drop,
            )
            .await;
        if id == 6 {
            assert_eq!(result.unwrap_err(), Error::Stale);
            continue;
        }
        let Reply::Playback(frame) = result.unwrap() else {
            panic!()
        };
        assert_eq!(frame.fen == frame.root.fen, steps == 0);
        println!("ply {steps}: {}", frame.fen);
    }
    assert_eq!(coach.library.workspace(None).await.unwrap().revision, 1);
}

#[tokio::test]
async fn coach_cancel_and_navigation_discard_pending_overlay() {
    let _guard = PROCESS_TEST.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut session = start(&db).await;
    let queue = Queue::pinned(install(dir.path()), db.engine_cache(), 1, 16)
        .await
        .unwrap();
    let mut coach = Coach {
        library: &db,
        engine: Some((&queue, Settings::default(), 100)),
        local: None,
    };
    let stop = CancellationToken::new();
    let card = session
        .run(request(2, EXPLAIN), &db, &coach, &stop, drop)
        .await
        .unwrap();
    assert!(matches!(card, Reply::Card { plan: None, .. }));
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let studio = LmStudio::new(server.local_addr().unwrap()).unwrap();
    let routes = routes();
    coach.local = Some((&studio, &routes));
    let cancel = CancellationToken::new();
    let work = session.run(request(3, EXPLAIN), &db, &coach, &cancel, drop);
    let (result, _) = tokio::join!(work, async {
        let socket = accept(&server, false).await;
        cancel.cancel();
        socket
    });
    assert_eq!(result.unwrap_err(), Error::Cancelled);
    assert_eq!(session.preview_sequence(), 1);
    playback(&mut session, &coach, 1).await;
    let work = session.run(request(8, EXPLAIN), &db, &coach, &stop, drop);
    let (result, ()) = tokio::join!(work, async {
        let (socket, plan) = accept(&server, false).await;
        db.workspace(Some((
            1,
            BoardAction::Open {
                game: 1,
                record: None,
            },
        )))
        .await
        .unwrap();
        respond(socket, plan).await;
    });
    assert_eq!(result.unwrap_err(), Error::Stale);
    assert_eq!(session.preview_sequence(), 3);
}
