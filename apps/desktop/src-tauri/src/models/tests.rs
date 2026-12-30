use super::*;
use crate::accounts::AccountAction;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{Duration, timeout},
};

async fn call(accounts: &Accounts, revision: u32, action: Value) -> Value {
    let input = serde_json::from_value(
        json!({"session":"owner","request":"test","revision":revision.to_string(),"action":action}),
    )
    .unwrap();
    let result = accounts.models.handle(accounts, input).await.unwrap();
    let wire = serde_json::to_value(result).unwrap();
    assert!(!wire.to_string().contains("test-secret"));
    wire
}
async fn serve(server: &TcpListener, body: Value) {
    let (mut socket, _) = server.accept().await.unwrap();
    let mut bytes = [0; 8192];
    let mut len = 0;
    loop {
        let n = socket.read(&mut bytes[len..]).await.unwrap();
        assert!(n > 0);
        len += n;
        if let Some((headers, payload)) = std::str::from_utf8(&bytes[..len])
            .unwrap()
            .split_once("\r\n\r\n")
        {
            if headers.contains("authorization:") {
                assert!(headers.contains("Bearer fixture"));
            }
            if headers.starts_with("GET") || serde_json::from_str::<Value>(payload).is_ok() {
                break;
            }
        }
    }
    let body = body.to_string();
    socket
        .write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
}
async fn exchange(request: impl Future<Output = Value>, server: impl Future<Output = ()>) -> Value {
    tokio::join!(request, server).0
}

#[tokio::test]
async fn models_local_and_paid_test() {
    timeout(Duration::from_secs(8), exercise()).await.unwrap();
}
async fn exercise() {
    let accounts = Accounts::default();
    let send = |rev, a| call(&accounts, rev, a);
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let tested = local(&accounts, &server).await;
    fund(&accounts, address.port(), &tested).await;
    revoke(&accounts).await;
    approve(&accounts, &server).await;
    interrupt(&accounts, &server).await;
    let stopped = send(0, json!("Stop")).await;
    assert!(stopped["remaining"].is_null());
    assert_eq!(stopped["local"], tested["local"]);
}

async fn local(accounts: &Accounts, server: &TcpListener) -> Value {
    let send = |rev, a| call(accounts, rev, a);
    let address = server.local_addr().unwrap();
    let bad = send(0, json!({"Discover":{"address":"192.0.2.1:1234"}})).await;
    assert_eq!(bad["status"], "Invalid");
    let list = exchange(
        send(1, json!({"Discover":{"address":address}})),
        serve(server, json!({"data":[{"id":"local"}]})),
    )
    .await;
    assert_eq!(list["models"][0], "local");
    let native = json!({"choices":[{"finish_reason":"tool_calls","message":{"role":"assistant","tool_calls":[{"id":"one","type":"function","function":{"name":"tempo_probe","arguments":"{\"ok\":true}"}}]}}],"usage":{"total_tokens":12}});
    let tested = exchange(
        send(
            2,
            json!({"Probe":{"address":address,"model":"local","summary":true,"limit":64}}),
        ),
        serve(server, native),
    )
    .await;
    assert_eq!(tested["local"][1]["mode"], "Native");
    tested
}
async fn fund(accounts: &Accounts, port: u16, tested: &Value) {
    let send = |rev, a| call(accounts, rev, a);
    let fund = json!({"Fund":{"key":"test-secret","save":false,"cents":1,"explain":{"model":"cloud","input":2,"output":4,"window":4096,"limit":64},"summary":null}});
    let funded = send(3, fund).await;
    assert_eq!(funded["cloud"][0], "cloud");
    assert_eq!(funded["local"], tested["local"]);
    accounts
        .models
        .state
        .lock()
        .await
        .cloud
        .as_mut()
        .unwrap()
        .use_test_server(port);
}
async fn revoke(accounts: &Accounts) {
    let send = |rev, a| call(accounts, rev, a);
    let preview = json!({"Preview":false});
    assert_eq!(send(4, preview.clone()).await["status"], "Offline");
    let dir = tempfile::tempdir().unwrap();
    let db = adapters::Library::open(dir.path()).await.unwrap();
    let online = || accounts.run(&db, "owner", 0, &AccountAction::Online);
    online().await.unwrap();
    let shown = send(5, preview.clone()).await;
    assert_eq!(shown["preview"]["maximum"], "8448");
    assert!(
        shown["preview"]["body"]
            .as_str()
            .unwrap()
            .contains(&PositionSnapshot::default().fen())
    );
    drop(accounts.drain().await);
    online().await.unwrap();
    assert_eq!(send(6, json!("Approve")).await["status"], "Stale");
}
async fn approve(accounts: &Accounts, server: &TcpListener) {
    let send = |rev, a| call(accounts, rev, a);
    send(7, json!({"Preview":false})).await;
    let result = exchange(
        send(8, json!("Approve")),
        serve(
            server,
            json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"hidden draft"}}],"usage":{"prompt_tokens":12,"completion_tokens":3,"total_tokens":15}})
        )
    ).await;
    assert_eq!(result["status"], "Tested");
    assert_eq!(result["remaining"], "9991552");
    assert_eq!(result["estimate"], "36");
    assert!(!result.to_string().contains("hidden draft"));
    println!("Local and cloud: {result}");
    assert_eq!(send(8, json!("Approve")).await["status"], "Stale");
}
async fn interrupt(accounts: &Accounts, server: &TcpListener) {
    let send = |rev, a| call(accounts, rev, a);
    send(9, json!({"Preview":false})).await;
    let interrupted = exchange(send(10, json!("Approve")), async {
        let (_socket, _) = server.accept().await.unwrap();
        drop(accounts.drain().await);
    })
    .await;
    assert_eq!(interrupted["status"], "Cancelled");
    assert_eq!(interrupted["remaining"], "9983104");
}
