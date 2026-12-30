use crate::CancellationToken;
use llm::{Attempt, Error, Mode, ModelId, Probe, negotiate};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{net::SocketAddr, time::Duration};
use tokio::sync::Mutex;

pub(crate) mod generation;

const MAX_BYTES: usize = 256 * 1024;
const DEADLINE: Duration = Duration::from_secs(45);

/// Share one instance across desktop callers. No implicit network operations.
pub struct LmStudio {
    client: Client,
    origin: String,
    gate: Mutex<()>,
}

impl LmStudio {
    pub fn new(address: SocketAddr) -> Result<Self, Error> {
        if !address.ip().is_loopback() || address.port() == 0 {
            return Err(Error::InvalidEndpoint);
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(3))
            .build()
            .map_err(|_| Error::Transport)?;
        Ok(Self {
            client,
            origin: format!("http://{address}/v1"),
            gate: Mutex::new(()),
        })
    }

    pub async fn models(&self, cancel: &CancellationToken) -> Result<Vec<ModelId>, Error> {
        self.run(cancel, async {
            let request = self.client.get(format!("{}/models", self.origin));
            let body = read(request).await?;
            let list: Models = serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse)?;
            if list.data.len() > 512 {
                return Err(Error::Oversized);
            }
            let mut ids = Vec::new();
            for entry in list.data {
                let id = ModelId::parse(&entry.id)?;
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            Ok(ids)
        })
        .await
    }

    pub async fn probe(&self, model: &ModelId, cancel: &CancellationToken) -> Result<Probe, Error> {
        self.run(
            cancel,
            negotiate(async |mode| self.attempt(model, mode).await),
        )
        .await
    }

    async fn run<T>(
        &self,
        cancel: &CancellationToken,
        work: impl Future<Output = Result<T, Error>>,
    ) -> Result<T, Error> {
        let _guard = self.gate.try_lock().map_err(|_| Error::Busy)?;
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(Error::Cancelled),
            result = tokio::time::timeout(DEADLINE, work) => result.map_err(|_| Error::Timeout)?,
        }
    }

    async fn attempt(&self, model: &ModelId, mode: Mode) -> Result<Attempt, Error> {
        let request = self.completion(payload(model, mode));
        match read(request).await {
            Ok(body) => {
                let reply = envelope(&body)?;
                Ok(Attempt {
                    matched: matches_probe(&reply, mode),
                    total_tokens: reply["usage"]["total_tokens"].as_u64(),
                })
            }
            // Some local servers reject unsupported request fields before inference.
            Err(Error::Status(400 | 422)) if mode != Mode::HostLed => Ok(Attempt {
                matched: false,
                total_tokens: None,
            }),
            Err(error) => Err(error),
        }
    }

    fn completion(&self, body: Value) -> RequestBuilder {
        self.client
            .post(format!("{}/chat/completions", self.origin))
            .header("Content-Type", "application/json")
            .body(body.to_string())
    }
}

pub(crate) fn envelope(body: &[u8]) -> Result<Value, Error> {
    let reply: Value = serde_json::from_slice(body).map_err(|_| Error::InvalidResponse)?;
    if reply.get("error").is_some() || !reply["choices"].is_array() {
        return Err(Error::InvalidResponse);
    }
    Ok(reply)
}

#[derive(Deserialize)]
struct Models {
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
}

pub(crate) async fn read(request: RequestBuilder) -> Result<Vec<u8>, Error> {
    let mut response = request.send().await.map_err(|_| Error::Transport)?;
    if response.status() != StatusCode::OK {
        return Err(Error::Status(response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
        if chunk.len() > MAX_BYTES - body.len() {
            return Err(Error::Oversized);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn payload(model: &ModelId, mode: Mode) -> Value {
    let instruction = match mode {
        Mode::Native => "Call tempo_probe once with ok set to true.",
        Mode::JsonSchema => "Return only the JSON object {\"ok\":true}.",
        Mode::HostLed => "Reply with only the word OK.",
    };
    let body = json!({
        "model": model.as_str(), "temperature": 0, "max_tokens": 64, "stream": false,
        "messages": [{"role":"user","content":instruction}]
    });
    let schema = json!({"type":"object","properties":{"ok":{"type":"boolean"}},
                        "required":["ok"],"additionalProperties":false});
    formatted(
        body,
        mode,
        "tempo_probe",
        "Confirm protocol support",
        schema,
    )
}

fn formatted(mut body: Value, mode: Mode, name: &str, description: &str, schema: Value) -> Value {
    match mode {
        Mode::Native => {
            body["tools"] = json!([{"type":"function","function":{
                "name":name,"description":description,"parameters":schema
            }}]);
        }
        Mode::JsonSchema => {
            body["response_format"] = json!({"type":"json_schema","json_schema":{
                "name":name,"strict":true,"schema":schema
            }});
        }
        Mode::HostLed => {}
    }
    body
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ack {
    ok: bool,
}

fn matches_probe(reply: &Value, mode: Mode) -> bool {
    if reply["choices"].as_array().map(Vec::len) != Some(1) {
        return false;
    }
    let choice = &reply["choices"][0];
    let message = &choice["message"];
    if message["role"] != "assistant"
        || !message["refusal"].is_null()
        || !message["function_call"].is_null()
    {
        return false;
    }
    let Some(value) = content(choice, mode, "tempo_probe") else {
        return false;
    };
    if mode == Mode::HostLed {
        value.trim() == "OK"
    } else {
        serde_json::from_str::<Ack>(value).is_ok_and(|ack| ack.ok)
    }
}

fn content<'a>(choice: &'a Value, mode: Mode, name: &str) -> Option<&'a str> {
    let message = &choice["message"];
    let calls = &message["tool_calls"];
    if mode == Mode::Native {
        let call = &calls[0];
        return (choice["finish_reason"] == "tool_calls"
            && calls.as_array().map(Vec::len) == Some(1)
            && call["type"] == "function"
            && call["id"].as_str().is_some_and(|id| !id.trim().is_empty())
            && call["function"]["name"] == name)
            .then(|| call["function"]["arguments"].as_str())?;
    }
    if choice["finish_reason"] != "stop"
        || !(calls.is_null() || calls.as_array().is_some_and(Vec::is_empty))
    {
        return None;
    }
    message["content"].as_str()
}
