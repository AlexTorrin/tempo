use adapters::{CancellationToken, LmStudio};
use llm::{Error, Mode, ModelId, Probe};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::{Duration, timeout},
};

struct Server(TcpListener);

async fn setup() -> (LmStudio, Server, CancellationToken) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let studio = LmStudio::new(listener.local_addr().unwrap()).unwrap();
    (studio, Server(listener), CancellationToken::new())
}

impl Server {
    async fn accept(&self, route: &str) -> (TcpStream, Value) {
        let (stream, _) = timeout(Duration::from_secs(3), self.0.accept())
            .await
            .unwrap()
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        assert_eq!(line, format!("{route} HTTP/1.1\r\n"));
        let mut size = 0;
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            let header = line.to_lowercase();
            assert!(!header.starts_with("authorization:"));
            if let Some(len) = header.strip_prefix("content-length:") {
                size = len.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; size];
        reader.read_exact(&mut body).await.unwrap();
        let data = if size == 0 {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap()
        };
        (reader.into_inner(), data)
    }

    async fn chat(&self, mode: Mode, status: u16, reply: Value) {
        let (stream, body) = self.accept("POST /v1/chat/completions").await;
        assert_eq!(body["model"], "manual:2");
        assert_eq!(body["max_tokens"], 64);
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert_eq!(body.get("tools").is_some(), mode == Mode::Native);
        assert_eq!(
            body.get("response_format").is_some(),
            mode == Mode::JsonSchema
        );
        send(stream, status, &reply.to_string()).await;
    }
}

async fn send(mut stream: TcpStream, status: u16, body: &str) {
    let response = format!(
        "HTTP/1.1 {status} Fixture\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await.unwrap();
}

fn native(args: &str) -> Value {
    json!({"choices":[{"finish_reason":"tool_calls","message":{
        "role":"assistant","tool_calls":[{"id":"one","type":"function",
        "function":{"name":"tempo_probe","arguments":args}}]
    }}],"usage":{"total_tokens":12}})
}

fn text(content: &str) -> Value {
    json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":content}}],
           "usage":{"total_tokens":7}})
}

#[tokio::test]
async fn discovery_and_native_probe() {
    let (api, server, token) = setup().await;
    let (result, ()) = tokio::join!(
        async {
            let ids = api.models(&token).await.unwrap();
            assert_eq!(ids.len(), 2);
            assert_eq!(ids[0].as_str(), "org/first");
            api.probe(&ids[1], &token).await
        },
        async {
            let (stream, _) = server.accept("GET /v1/models").await;
            send(
                stream,
                200,
                r#"{"data":[{"id":"org/first"},{"id":"manual:2"},{"id":"org/first"}]}"#,
            )
            .await;
            server
                .chat(Mode::Native, 200, native(r#"{"ok":true}"#))
                .await;
        }
    );
    assert_eq!(
        result,
        Ok(Probe {
            mode: Mode::Native,
            attempts: 1,
            total_tokens: Some(12)
        })
    );
}

#[tokio::test]
async fn manual_model_rejects_injected_arguments_then_negotiates_schema() {
    let (api, server, token) = setup().await;
    let id = ModelId::parse("manual:2").unwrap();
    let (result, ()) = tokio::join!(api.probe(&id, &token), async {
        server
            .chat(
                Mode::Native,
                200,
                native(r#"{"ok":true,"tool":"notes.save"}"#),
            )
            .await;
        server
            .chat(Mode::JsonSchema, 200, text(r#"{"ok":true}"#))
            .await;
    });
    assert_eq!(
        result,
        Ok(Probe {
            mode: Mode::JsonSchema,
            attempts: 2,
            total_tokens: Some(19)
        })
    );
}

#[tokio::test]
async fn host_led_requires_positive_confirmation_and_stops_after_three_calls() {
    let (api, server, token) = setup().await;
    let id = ModelId::parse("manual:2").unwrap();
    for (answer, expected) in [
        (
            "OK",
            Ok(Probe {
                mode: Mode::HostLed,
                attempts: 3,
                total_tokens: None,
            }),
        ),
        ("<script>OK</script>", Err(Error::InvalidResponse)),
    ] {
        let (result, ()) = tokio::join!(api.probe(&id, &token), async {
            server.chat(Mode::Native, 422, json!({})).await;
            server
                .chat(Mode::JsonSchema, 200, text(r#"{"ok":false,"ok":true}"#))
                .await;
            server.chat(Mode::HostLed, 200, text(answer)).await;
        });
        assert_eq!(result, expected);
    }
}

#[tokio::test]
async fn loopback_only_no_redirect_or_retry() {
    assert!(matches!(
        LmStudio::new("192.0.2.1:1234".parse().unwrap()),
        Err(Error::InvalidEndpoint)
    ));
    let (api, server, token) = setup().await;
    let id = ModelId::parse("manual:2").unwrap();
    let (result, ()) = tokio::join!(api.probe(&id, &token), async {
        let (mut stream, _) = server.accept("POST /v1/chat/completions").await;
        stream
            .write_all(
                b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n",
            )
            .await
            .unwrap();
    });
    assert_eq!(result, Err(Error::Status(307)));
    let (result, ()) = tokio::join!(
        api.probe(&id, &token),
        server.chat(Mode::Native, 429, json!({"error":"private"}))
    );
    assert_eq!(result, Err(Error::Status(429)));
}

#[tokio::test]
async fn cancellation_releases_slot_and_invalid_discovery_is_atomic() {
    let (api, server, token) = setup().await;
    let id = ModelId::parse("manual:2").unwrap();
    let (result, ()) = tokio::join!(api.probe(&id, &token), async {
        let _held = server.accept("POST /v1/chat/completions").await;
        assert_eq!(api.models(&token).await, Err(Error::Busy));
        token.cancel();
    });
    assert_eq!(result, Err(Error::Cancelled));
    assert_eq!(api.models(&token).await, Err(Error::Cancelled));
    let token = CancellationToken::new();
    for (body, error) in [
        (
            r#"{"data":[{"id":"one"},{"id":""}]}"#.to_owned(),
            Error::InvalidModel,
        ),
        ("x".repeat(262145), Error::Oversized),
        ("{}".to_owned(), Error::InvalidResponse),
    ] {
        let (result, ()) = tokio::join!(api.models(&token), async {
            let (stream, _) = server.accept("GET /v1/models").await;
            send(stream, 200, &body).await;
        });
        assert_eq!(result, Err(error));
    }
}
