use super::*;
use game_library::Platform::{ChessCom, Lichess};
use serde_json::json;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::{Duration, timeout},
};

const PGN: &str = "[White \"Alice\"]\n[Black \"Bob\"]\n\n1.e4 e5 1-0\n";
const BASE: &str = "https://api.chess.com/pub/player/alice/games";

struct Server(TcpListener);

async fn setup() -> (
    tempfile::TempDir,
    Library,
    Providers,
    Server,
    CancellationToken,
) {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut providers = Providers::new().unwrap();
    providers.origin = Some(format!("http://{}", listener.local_addr().unwrap()));
    providers.set_offline(false);
    (
        dir,
        db,
        providers,
        Server(listener),
        CancellationToken::new(),
    )
}

impl Server {
    async fn accept(&self, path: &str) -> TcpStream {
        let (socket, _) = timeout(Duration::from_secs(3), self.0.accept())
            .await
            .unwrap()
            .unwrap();
        let mut reader = BufReader::new(socket);
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut request).await.unwrap(), 0);
        }
        println!("{}", request.lines().next().unwrap());
        assert!(
            request.starts_with(&format!("GET {path} "))
                || request.starts_with(&format!("GET {path}&")),
            "{request}"
        );
        reader.into_inner()
    }

    async fn send(&self, path: &str, body: &str) {
        reply(self.accept(path).await, "200 OK", body).await
    }

    async fn quiet(&self) {
        assert!(
            timeout(Duration::from_millis(50), self.0.accept())
                .await
                .is_err()
        );
    }
}

async fn reply(mut socket: TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

fn export(id: &str, stamp: i64, status: &str) -> String {
    json!({"id":id,"createdAt":stamp,"variant":"standard","status":status,"pgn":PGN}).to_string()
}

async fn positions(db: &Library) -> Vec<(String, i64)> {
    query_as("SELECT username,position FROM accounts JOIN sync_cursors ON account_id=id ORDER BY username")
        .fetch_all(&db.0).await.unwrap()
}

#[tokio::test]
async fn serialized_shared_export_overlap_restart_and_restore() {
    let (dir, db, api, server, token) = setup().await;
    let game = export("ABC12345", 1_700_100_000_000, "resign");
    let body = format!(
        "{game}\n\n{}",
        export("skipped", 1_700_100_000_001, "started")
    );
    let (a, b, ()) = tokio::join!(
        biased;
        api.refresh(&db, Lichess, "Alice", &token),
        api.refresh(&db, Lichess, "Bob", &token),
        async {
            let socket = server.accept("/api/games/user/Alice?sort=dateAsc").await;
            server.quiet().await;
            reply(socket, "200 OK", &body).await;
            server.send("/api/games/user/Bob?sort=dateAsc", &game).await;
        }
    );
    assert_eq!(a.unwrap().skipped, 1);
    assert_eq!(b.unwrap().processed, 1);
    let before = positions(&db).await;
    assert_eq!(
        before,
        [
            ("Alice".into(), 1_700_100_000_001),
            ("Bob".into(), 1_700_100_000_000)
        ]
    );
    let backup = db.backup().await.unwrap();
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let updated = format!("{game}\n{}", export("ABC67890", 1_700_200_000_000, "mate"));
    let (r, ()) = tokio::join!(
        api.refresh(&db, Lichess, "alice", &token),
        server.send("/api/games/user/alice?since=1700013600001", &updated)
    );
    assert_eq!(r.unwrap().processed, 2);
    let summary = db.summary().await.unwrap();
    assert_eq!(summary.games, 2);
    assert!(db.restore(&backup, summary.revision, 0).await.unwrap());
    assert_eq!(positions(&db).await, before);
    assert_eq!(db.summary().await.unwrap().games, 1);
    let players = db.perspectives(1).await.unwrap();
    assert_eq!(players.len(), 2);
    println!("Restored: {players:?}, cursors {before:?}");
}

#[tokio::test]
async fn archive_interruption_replays_partial_month_and_refreshes_latest() {
    let (dir, db, api, server, token) = setup().await;
    let index =
        json!({"archives":[format!("{BASE}/2026/02"),format!("{BASE}/2026/01")]}).to_string();
    let game =
        json!({"rules":"chess","url":"https://www.chess.com/game/live/42","end_time":42,"pgn":PGN});
    let games = json!({"games":[game,{"rules":"chess","url":"ignored"}]}).to_string();
    let bad = json!({"games":[game,{"rules":"chess","url":"https://evil.invalid/1","end_time":2,"pgn":PGN}]}).to_string();
    let (result, ()) = tokio::join!(api.refresh(&db, ChessCom, "Alice", &token), async {
        server
            .send("/pub/player/alice/games/archives", &index)
            .await;
        server
            .send("/pub/player/alice/games/2026/01", r#"{"games":[]}"#)
            .await;
        server.send("/pub/player/alice/games/2026/02", &bad).await;
    });
    assert_eq!(result.unwrap_err(), Error::InvalidResponse);
    assert_eq!(positions(&db).await, [("Alice".into(), 202601)]);
    assert_eq!(db.summary().await.unwrap().games, 1);
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    for first in [true, false] {
        let (result, ()) = tokio::join!(api.refresh(&db, ChessCom, "Alice", &token), async {
            server
                .send("/pub/player/alice/games/archives", &index)
                .await;
            if first {
                server
                    .send("/pub/player/alice/games/2026/01", r#"{"games":[]}"#)
                    .await;
            }
            server.send("/pub/player/alice/games/2026/02", &games).await;
        });
        assert_eq!(result.unwrap().skipped, 1);
        assert_eq!(positions(&db).await, [("Alice".into(), 202602)]);
        assert_eq!(db.summary().await.unwrap().games, 1);
    }
}

#[tokio::test]
async fn cancel_and_offline_interrupt_active_and_queued_requests() {
    let (_dir, db, api, server, token) = setup().await;
    let path = "/api/games/user/Alice?sort=dateAsc";
    let (r, ()) = tokio::join!(api.refresh(&db, Lichess, "Alice", &token), async {
        let _held = server.accept(path).await;
        token.cancel();
    });
    assert_eq!(r.unwrap_err(), Error::Cancelled);
    let token = CancellationToken::new();
    let (a, b, ()) = tokio::join!(
        biased;
        api.refresh(&db, Lichess, "Alice", &token),
        api.refresh(&db, Lichess, "Bob", &token),
        async {
            let _held = server.accept(path).await;
            api.set_offline(true);
        }
    );
    for r in [a, b, api.refresh(&db, ChessCom, "Alice", &token).await] {
        assert_eq!(r.unwrap_err(), Error::Offline);
    }
    server.quiet().await;
    assert!(positions(&db).await.is_empty());
}

#[tokio::test]
async fn cancelled_second_page_resumes_at_inclusive_boundary() {
    let (dir, db, api, server, token) = setup().await;
    let stamp = 1_700_000_000_000;
    let first = (0..199)
        .map(|i| export("ignored", stamp + i, "aborted"))
        .collect::<Vec<_>>()
        .join("\n");
    let last = export("ABC12345", stamp + 199, "mate");
    let page = format!("{first}\n{last}");
    let path = "/api/games/user/Alice?since=1700000000199";
    let (r, ()) = tokio::join!(api.refresh(&db, Lichess, "Alice", &token), async {
        server
            .send("/api/games/user/Alice?sort=dateAsc", &page)
            .await;
        let _held = server.accept(path).await;
        token.cancel();
    });
    assert_eq!(r.unwrap_err(), Error::Cancelled);
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let token = CancellationToken::new();
    let next = format!("{last}\n{}", export("ABC12346", stamp + 199, "draw"));
    let (r, ()) = tokio::join!(
        api.refresh(&db, Lichess, "Alice", &token),
        server.send(path, &next)
    );
    assert_eq!(r.unwrap().processed, 2);
    assert_eq!(db.summary().await.unwrap().games, 2);
}

#[tokio::test]
async fn transient_retry_then_host_deadline_survives_restart() {
    let (dir, db, api, server, token) = setup().await;
    let path = "/api/games/user/Alice?sort=dateAsc";
    let start = http::now().as_secs();
    let (r, ()) = tokio::join!(api.refresh(&db, Lichess, "Alice", &token), async {
        reply(server.accept(path).await, "503 Unavailable", "").await;
        reply(
            server.accept(path).await,
            "429 Limited\r\nRetry-After: 120",
            "",
        )
        .await;
    });
    let err = r.unwrap_err();
    assert!(matches!(err,Error::RetryAt(t) if t >= start+120));
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    assert_eq!(
        api.refresh(&db, Lichess, "Bob", &token).await.unwrap_err(),
        err
    );
    let (r, ()) = tokio::join!(
        api.refresh(&db, ChessCom, "Alice", &token),
        server.send(
            "/pub/player/alice/games/archives",
            r#"{"archives":["https://evil.invalid/2026/01"]}"#
        )
    );
    assert_eq!(r.unwrap_err(), Error::InvalidResponse);
    server.quiet().await;
    assert!(positions(&db).await.is_empty());
}

#[tokio::test]
async fn invalid_user_redirect_and_oversized_body_do_not_advance() {
    let (_dir, db, api, server, token) = setup().await;
    assert_eq!(
        api.refresh(&db, Lichess, "../", &token).await.unwrap_err(),
        Error::InvalidAccount
    );
    let path = "/api/games/user/Alice?sort=dateAsc";
    let (r, ()) = tokio::join!(api.refresh(&db, Lichess, "Alice", &token), async {
        reply(
            server.accept(path).await,
            "302 Found\r\nLocation: /redirect",
            "",
        )
        .await;
    });
    assert_eq!(r.unwrap_err(), Error::Status(302));
    let (r, ()) = tokio::join!(api.refresh(&db, Lichess, "Alice", &token), async {
        server
            .accept(path)
            .await
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 20000000\r\n\r\n")
            .await
            .unwrap();
    });
    assert_eq!(r.unwrap_err(), Error::Limit);
    assert!(positions(&db).await.is_empty());
}
