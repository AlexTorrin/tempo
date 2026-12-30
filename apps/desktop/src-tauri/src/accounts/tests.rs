use super::*;
use crate::library::dispatch;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::{Duration, timeout},
};

async fn call(db: &Library, service: &Accounts, action: Value) -> Value {
    let revision = db.summary().await.unwrap().revision.to_string();
    let input = serde_json::from_value(
        json!({"session":"test", "request":"manual", "revision":revision, "action":action}),
    )
    .unwrap();
    let reply = dispatch(db, service, input).await.unwrap();
    serde_json::to_value(reply).unwrap()
}

fn configure(site: &str, username: &str, connected: bool) -> Value {
    json!({"Accounts":{"Configure":{"site":site,"username":username,"connected":connected}}})
}
fn refresh(site: &str, username: &str) -> Value {
    json!({"Accounts":{"Refresh":{"site":site,"username":username}}})
}

async fn serve(server: &TcpListener, path: &str, body: Value) {
    let (socket, _) = server.accept().await.unwrap();
    let mut socket = BufReader::new(socket);
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") {
        assert_ne!(socket.read_line(&mut request).await.unwrap(), 0);
    }
    assert!(request.starts_with(&format!("GET {path}")), "{request}");
    let body = body.to_string();
    let response = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

#[tokio::test]
async fn manual_import_through_library_ipc() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let service = Accounts {
        providers: OnceLock::from(
            Providers::loopback(server.local_addr().unwrap().port()).unwrap(),
        ),
        ..Default::default()
    };
    let send = |action| call(&db, &service, action);
    assert_eq!(
        send(configure("Lichess", "../bad", true)).await["account_result"],
        "InvalidAccount"
    );
    for (site, name) in [
        ("Lichess", "Alice"),
        ("Lichess", "Bob"),
        ("ChessCom", "alice"),
    ] {
        assert_eq!(
            send(configure(site, name, true)).await["account_result"],
            "Connected"
        );
    }
    assert_eq!(
        send(configure("Lichess", "ALICE", true)).await["account_result"],
        "Unchanged"
    );
    assert!(matches!(
        service.run(&db, 0, &AccountAction::Online).await,
        Ok(Outcome::Stale)
    ));
    let alice = refresh("Lichess", "Alice");
    assert_eq!(send(alice.clone()).await["account_result"], "Interrupted");
    assert_eq!(send(json!({"Accounts":"Online"})).await["offline"], false);
    let pgn = "[White \"Alice\"]\n[Black \"Bob\"]\n\n1.e4 e5 1-0\n";
    let game = json!({"id":"ABC12345","variant":"standard","createdAt":1700100000000_i64,"status":"resign","pgn":pgn});
    let exchange = async {
        let (bad, ()) = tokio::join!(
            send(alice.clone()),
            serve(&server, "/api/games/user/Alice", json!({}))
        );
        assert_eq!(bad["account_result"], "ProviderData");
        for name in ["Alice", "Bob"] {
            let path = format!("/api/games/user/{name}");
            let (reply, ()) = tokio::join!(
                send(refresh("Lichess", name)),
                serve(&server, &path, game.clone())
            );
            assert_eq!(reply["account_result"]["Refreshed"]["processed"], 1);
            assert_eq!(reply["games"], "1");
        }
        let (reply, ()) = tokio::join!(send(refresh("ChessCom", "alice")), async {
            serve(
                &server,
                "/pub/player/alice/games/archives",
                json!({"archives":["https://api.chess.com/pub/player/alice/games/2026/02"]}),
            )
            .await;
            serve(&server,"/pub/player/alice/games/2026/02",json!({"games":[{"rules":"chess","url":"https://www.chess.com/game/live/42","end_time":42,"pgn":pgn}]})).await;
        });
        assert_eq!(reply["games"], "2");
        assert_eq!(reply["accounts"][0]["white"], "1");
        assert_eq!(reply["accounts"][1]["white"], "1");
        assert_eq!(reply["accounts"][2]["black"], "1");
        println!("{} games: {}", reply["games"], reply["accounts"]);
        let backup = db.backup().await.unwrap();
        assert_eq!(
            send(configure("Lichess", "Bob", false)).await["accounts"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            send(refresh("Lichess", "Bob")).await["account_result"],
            "InvalidAccount"
        );
        let (result, restored) = tokio::join!(send(alice), async {
            let (_socket, _) = server.accept().await.unwrap();
            send(json!({"Restore":{"name":backup,"board":"0"}})).await
        });
        assert_eq!(result["account_result"], "Interrupted");
        assert_eq!(restored["notice"], "Restored");
        assert_eq!(restored["offline"], true);
        assert_eq!(restored["accounts"], reply["accounts"]);
    };
    timeout(Duration::from_secs(8), exchange).await.unwrap();
}
