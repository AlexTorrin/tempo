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

#[tokio::test]
async fn background_offline_restart_and_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let new_service = || Accounts {
        providers: OnceLock::from(
            Providers::loopback(server.local_addr().unwrap().port()).unwrap(),
        ),
        ..Default::default()
    };
    let schedule = |minutes| json!({"Accounts":{"Schedule":{"site":"Lichess","username":"Alice","minutes":minutes}}});
    let online = || json!({"Accounts":"Online"});
    let first = async {
        let db = Library::open(dir.path()).await.unwrap();
        let service = new_service();
        let send = |action| call(&db, &service, action);
        send(configure("Lichess", "Alice", true)).await;
        assert_eq!(send(schedule(4)).await["account_result"], "InvalidSchedule");
        assert_eq!(send(schedule(15)).await["accounts"][0]["minutes"], 15);
        send(online()).await;
        tokio::join!(service.tick(&db), async {
            let (_socket, _) = server.accept().await.unwrap();
            assert_eq!(send(Value::Null).await["progress"]["syncing"], true);
            assert_eq!(send(json!({"Accounts":"Offline"})).await["offline"], true);
        });
        service.close().await;
    };
    timeout(Duration::from_secs(5), first).await.unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let service = new_service();
    let send = |action| call(&db, &service, action);
    let resume = async {
        assert!(service.offline());
        service.tick(&db).await;
        assert_eq!(send(online()).await["accounts"][0]["minutes"], 15);
        let game = json!({"id":"ABC12345","variant":"standard","createdAt":1700100000000_i64,
            "status":"resign","pgn":"[White \"Alice\"]\n[Black \"Bob\"]\n\n1.e4 e5 1-0\n"});
        tokio::join!(
            service.tick(&db),
            serve(&server, "/api/games/user/Alice", game)
        );
        service.tick(&db).await;
        let snapshot = send(json!({"Accounts":{"StartQuick":{"nodes":20000}}})).await;
        assert_eq!(snapshot["account_result"], "SelectEngine");
        assert_eq!(snapshot["games"], "1");
        assert_eq!(snapshot["progress"]["pending"], "1");
        println!(
            "After restart: {} {}",
            snapshot["accounts"], snapshot["progress"]
        );
        send(json!({"Accounts":{"Schedule":{"site":"Lichess","username":"Alice","minutes":null}}}))
            .await;
        send(schedule(5)).await;
        tokio::join!(service.tick(&db), async {
            let (_socket, _) = server.accept().await.unwrap();
            service.close().await;
        });
        assert_eq!(send(online()).await["offline"], true);
    };
    timeout(Duration::from_secs(5), resume).await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn background_pause_drains_engine_and_keeps_job() {
    use game_library::{Format, Import, LibraryStore};
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    db.save(&Import::prepare(Format::Manual, "test", "e4").unwrap())
        .await
        .unwrap();
    let executable = dir.path().join("engine");
    fs::write(
        &executable,
        r#"#!/bin/sh
while read -r line; do
 case "$line" in
    uci)
        echo 'id name Stockfish test'
        echo 'option name Hash type spin default 16 min 1 max 64'
        echo 'option name Threads type spin default 1 min 1 max 4'
        echo 'option name MultiPV type spin default 1 min 1 max 3'
        echo uciok ;;
    isready) echo readyok ;;
    'go nodes 20000') touch "$0.started" ;;
    stop) echo bestmove e2e4 ;;
    quit) touch "$0.done"; exit 0 ;;
 esac
done
"#,
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let queue = engine::Queue::pinned(
        engine::Installation {
            executable,
            networks: vec![],
        },
        db.engine_cache(),
        1,
        16,
    )
    .await
    .unwrap();
    let service = Accounts::default();
    service.quick.install("test".into(), queue).await;
    assert!(!service.quick.start("other", 20000).await);
    assert!(!service.quick.start("test", 0).await);
    let send = |action| call(&db, &service, action);
    assert_eq!(
        send(json!({"Accounts":{"StartQuick":{"nodes":20000}}})).await["account_result"],
        "QuickStarted"
    );
    let pause = async {
        while !dir.path().join("engine.started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let reply = send(json!({"Accounts":"PauseQuick"})).await;
        assert!(dir.path().join("engine.done").exists());
        assert_eq!(reply["progress"]["running"], false);
        assert_eq!(reply["progress"]["pending"], "1");
        assert_eq!(reply["progress"]["nodes"], Value::Null);
    };
    timeout(Duration::from_secs(5), async {
        tokio::join!(service.quick.tick(&db), pause)
    })
    .await
    .unwrap();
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
        service.run(&db, "test", 0, &AccountAction::Online).await,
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
