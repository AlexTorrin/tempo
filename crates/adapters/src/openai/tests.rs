use super::*;
use llm::{ModelId, Pricing};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const COST: u64 = 8448;

async fn setup() -> (OpenAi, TcpListener) {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let route = |name| {
        Some(CloudRoute {
            model: ModelId::parse(name).unwrap(),
            max_tokens: 64,
            pricing: Pricing {
                input: 2,
                output: 4,
                window: 4096,
            },
        })
    };
    let mut cloud = OpenAi::new(
        ApiKey::session("fixture".into()).unwrap(),
        route("explain"),
        route("summary"),
        COST,
    )
    .unwrap();
    cloud.endpoint = format!(
        "http://{}/v1/chat/completions",
        server.local_addr().unwrap()
    );
    (cloud, server)
}

fn preview(cloud: &OpenAi) -> Result<CloudPreview, Error> {
    cloud.preview(
        Purpose::Interactive,
        Task::Explain,
        &PositionSnapshot::default(),
    )
}

async fn accept(server: &TcpListener, expected: &str) -> TcpStream {
    let (stream, _) = timeout(Duration::from_secs(3), server.accept())
        .await
        .unwrap()
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    assert_eq!(line, "POST /v1/chat/completions HTTP/1.1\r\n");
    let mut auth = false;
    loop {
        line.clear();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        auth |= line.eq_ignore_ascii_case("authorization: Bearer fixture\r\n");
    }
    assert!(auth);
    let mut bytes = vec![0; expected.len()];
    reader.read_exact(&mut bytes).await.unwrap();
    assert_eq!(bytes, expected.as_bytes());
    reader.into_inner()
}

#[tokio::test]
async fn only_the_approved_position_is_sent_once() {
    let (cloud, server) = setup().await;
    cloud.set_online(true);
    cloud.opt_in();
    let pending = preview(&cloud).unwrap();
    let stale = preview(&cloud).unwrap();
    let body = pending.body().to_owned();
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["model"], "explain");
    assert_eq!(
        json["messages"][1]["content"],
        PositionSnapshot::default().fen()
    );
    assert_eq!(json["messages"].as_array().unwrap().len(), 2);
    assert_eq!(json["store"], false);
    assert_eq!(json["max_completion_tokens"], 64);
    assert!(!body.contains("fixture"));
    let cancel = CancellationToken::new();
    let (report, ()) = tokio::join!(cloud.approve(pending, &cancel), async {
        let mut stream = accept(&server, &body).await;
        let reply = json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Draft"}}],
            "usage":{"prompt_tokens":12,"completion_tokens":3,"total_tokens":15}}).to_string();
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}",
                    reply.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
    });
    let report = report.unwrap();
    assert_eq!(report.draft.unwrap().as_str(), "Draft");
    assert_eq!(report.tokens, Some(15));
    assert_eq!(report.estimated_nano_usd, Some(36));
    assert_eq!(
        cloud.approve(stale, &cancel).await.err(),
        Some(Error::SpendLimit)
    );
    println!(
        "15 tokens, estimated 36 nano-USD, reserved {}, second approval denied",
        report.reserved_nano_usd
    );
}

#[tokio::test]
async fn offline_consent_and_revocation_prevent_traffic() {
    let (cloud, server) = setup().await;
    assert_eq!(preview(&cloud).err(), Some(Error::Offline));
    cloud.set_online(true);
    assert_eq!(preview(&cloud).err(), Some(Error::ConsentRequired));
    cloud.opt_in();
    let background = || {
        cloud.preview(
            Purpose::Background,
            Task::Summarize,
            &PositionSnapshot::default(),
        )
    };
    assert_eq!(background().err(), Some(Error::ConsentRequired));
    cloud.allow_background(true);
    let pending = background().unwrap();
    assert!(pending.body().contains("\"model\":\"summary\""));
    cloud.stop();
    cloud.opt_in();
    assert_eq!(background().err(), Some(Error::ConsentRequired));
    let cancel = CancellationToken::new();
    assert_eq!(
        cloud.approve(pending, &cancel).await.err(),
        Some(Error::ConsentRequired)
    );
    cancel.cancel();
    assert_eq!(
        cloud.approve(preview(&cloud).unwrap(), &cancel).await.err(),
        Some(Error::Cancelled)
    );
    assert_eq!(cloud.remaining_nano_usd(), COST);
    assert!(
        timeout(Duration::from_millis(50), server.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn no_redirect_or_tool_dispatch() {
    for status in [307, 200] {
        let (cloud, server) = setup().await;
        cloud.set_online(true);
        cloud.opt_in();
        let pending = preview(&cloud).unwrap();
        let body = pending.body().to_owned();
        let cancel = CancellationToken::new();
        let (result, ()) = tokio::join!(cloud.approve(pending, &cancel), async {
            let mut stream = accept(&server, &body).await;
            let reply = json!({"choices":[{"finish_reason":"tool_calls","message":{
                "role":"assistant","tool_calls":[{"function":{"name":"notes.save"}}]}}],
                "usage":{"prompt_tokens":12,"completion_tokens":3,"total_tokens":99}})
            .to_string();
            let response = format!(
                "HTTP/1.1 {status} Fixture\r\nLocation: http://{}/other\r\nContent-Length: {}\r\n\r\n{reply}",
                server.local_addr().unwrap(),
                reply.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let report = result.unwrap();
        let expected = if status == 307 {
            Error::Status(307)
        } else {
            Error::InvalidResponse
        };
        assert_eq!(report.draft.err(), Some(expected));
        assert_eq!(report.tokens, None);
        assert_eq!(report.estimated_nano_usd, None);
        assert_eq!(cloud.remaining_nano_usd(), 0);
    }
}

#[tokio::test]
async fn stop_and_offline_interrupt_active_requests_without_refund() {
    for offline in [true, false] {
        let (cloud, server) = setup().await;
        cloud.set_online(true);
        cloud.opt_in();
        let pending = preview(&cloud).unwrap();
        let concurrent = preview(&cloud).unwrap();
        let body = pending.body().to_owned();
        let cancel = CancellationToken::new();
        let (result, _stream) = tokio::join!(cloud.approve(pending, &cancel), async {
            let stream = accept(&server, &body).await;
            assert_eq!(
                cloud.approve(concurrent, &cancel).await.err(),
                Some(Error::Busy)
            );
            if offline {
                cloud.set_online(false);
            } else {
                cloud.stop();
            }
            stream
        });
        let report = result.unwrap();
        assert_eq!(report.draft.err(), Some(Error::Cancelled));
        assert_eq!(report.estimated_nano_usd, None);
        assert_eq!(cloud.remaining_nano_usd(), 0);
    }
}
