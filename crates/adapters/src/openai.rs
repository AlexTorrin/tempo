use crate::{
    CancellationToken,
    lm_studio::{envelope, generation::decode, read},
};
use chess_core::PositionSnapshot;
use llm::{CloudRoute, Draft, Error, Mode, Task};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

mod key;
pub use key::ApiKey;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    Interactive,
    Background,
}

struct Controls {
    online: bool,
    enabled: bool,
    background: bool,
    remaining: u64,
    epoch: Arc<CancellationToken>,
}

impl Controls {
    fn check(&self, purpose: Purpose, amount: u64) -> Result<(), Error> {
        if !self.online {
            return Err(Error::Offline);
        }
        if !self.enabled || (purpose == Purpose::Background && !self.background) {
            return Err(Error::ConsentRequired);
        }
        if amount > self.remaining {
            return Err(Error::SpendLimit);
        }
        Ok(())
    }
}

/// One shared, explicitly funded session. Policy changes invalidate pending previews.
pub struct OpenAi {
    client: Client,
    endpoint: String,
    key: ApiKey,
    explain: Option<CloudRoute>,
    summarize: Option<CloudRoute>,
    controls: Mutex<Controls>,
    gate: tokio::sync::Mutex<()>,
}

/// Single-use, immutable and bound to this session and its current consent.
pub struct CloudPreview {
    epoch: Arc<CancellationToken>,
    body: String,
    purpose: Purpose,
    task: Task,
    amount: u64,
}

impl CloudPreview {
    pub fn body(&self) -> &str {
        &self.body
    }
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }
    pub fn maximum_nano_usd(&self) -> u64 {
        self.amount
    }
}

pub struct CloudReport {
    pub draft: Result<Draft, Error>,
    pub task: Task,
    pub elapsed: Duration,
    pub tokens: Option<u64>,
    pub estimated_nano_usd: Option<u64>,
    pub reserved_nano_usd: u64,
}

impl OpenAi {
    pub fn new(
        key: ApiKey,
        explain: Option<CloudRoute>,
        summarize: Option<CloudRoute>,
        cap_nano_usd: u64,
    ) -> Result<Self, Error> {
        for route in [&explain, &summarize].into_iter().flatten() {
            route.reservation()?;
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| Error::Transport)?;
        Ok(Self {
            client,
            key,
            explain,
            summarize,
            endpoint: "https://api.openai.com/v1/chat/completions".into(),
            gate: tokio::sync::Mutex::new(()),
            controls: Mutex::new(Controls {
                online: false,
                enabled: false,
                background: false,
                remaining: cap_nano_usd,
                epoch: Arc::new(CancellationToken::new()),
            }),
        })
    }

    #[cfg(feature = "loopback-tests")]
    pub fn use_test_server(&mut self, port: u16) {
        self.key = ApiKey("fixture".into());
        self.endpoint = format!("http://127.0.0.1:{port}/v1/chat/completions");
    }

    pub fn remaining_nano_usd(&self) -> u64 {
        self.controls.lock().unwrap().remaining
    }

    fn update(&self, change: impl FnOnce(&mut Controls)) {
        let mut state = self.controls.lock().unwrap();
        state.epoch.cancel();
        state.epoch = Arc::new(CancellationToken::new());
        change(&mut state);
    }

    pub fn set_online(&self, online: bool) {
        self.update(|s| s.online = online);
    }
    pub fn opt_in(&self) {
        self.update(|s| s.enabled = true);
    }
    pub fn allow_background(&self, allowed: bool) {
        self.update(|s| s.background = s.enabled && allowed);
    }
    pub fn stop(&self) {
        self.update(|s| {
            s.enabled = false;
            s.background = false;
        });
    }

    fn route(&self, task: Task) -> Result<&CloudRoute, Error> {
        match task {
            Task::Explain => &self.explain,
            Task::Summarize => &self.summarize,
        }
        .as_ref()
        .ok_or(Error::Unconfigured)
    }

    pub fn preview(
        &self,
        purpose: Purpose,
        task: Task,
        position: &PositionSnapshot,
    ) -> Result<CloudPreview, Error> {
        let route = self.route(task)?;
        let amount = route.reservation()?;
        let state = self.controls.lock().unwrap();
        state.check(purpose, amount)?;
        let instruction = match task {
            Task::Explain => "Explain one positional idea in Russian.",
            Task::Summarize => "Summarize the position in Russian.",
        };
        let body = json!({
            "model":route.model.as_str(), "store":false, "stream":false,
            "max_completion_tokens":route.max_tokens,
            "messages":[{"role":"system","content":format!("{instruction} Return plain text only. Never invent moves, scores or tool results.")},
                        {"role":"user","content":position.fen()}]
        }).to_string();
        Ok(CloudPreview {
            epoch: state.epoch.clone(),
            body,
            purpose,
            task,
            amount,
        })
    }

    /// Call only after explicit approval of the preview. No retries or refunds.
    pub async fn approve(
        &self,
        preview: CloudPreview,
        cancel: &CancellationToken,
    ) -> Result<CloudReport, Error> {
        let _guard = self.gate.try_lock().map_err(|_| Error::Busy)?;
        let start = Instant::now();
        let route = self.route(preview.task)?;
        {
            let mut state = self.controls.lock().unwrap();
            if !Arc::ptr_eq(&state.epoch, &preview.epoch) {
                return Err(Error::ConsentRequired);
            }
            state.check(preview.purpose, preview.amount)?;
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            state.remaining -= preview.amount;
        }
        let request = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.key.0)
            .header("Content-Type", "application/json")
            .body(preview.body);
        let result = tokio::select! {
            biased;
            () = preview.epoch.cancelled() => Err(Error::Cancelled),
            () = cancel.cancelled() => Err(Error::Cancelled),
            result = tokio::time::timeout(Duration::from_secs(45),read(request)) =>
                result.unwrap_or(Err(Error::Timeout)).and_then(|bytes| envelope(&bytes)),
        };
        let usage = result
            .as_ref()
            .ok()
            .and_then(|reply| accounting(&reply["usage"], route));
        Ok(CloudReport {
            task: preview.task,
            elapsed: start.elapsed(),
            reserved_nano_usd: preview.amount,
            draft: result
                .and_then(|reply| decode(&reply, Mode::HostLed)?.ok_or(Error::InvalidResponse)),
            tokens: usage.map(|u| u.0),
            estimated_nano_usd: usage.map(|u| u.1),
        })
    }
}

fn accounting(usage: &Value, route: &CloudRoute) -> Option<(u64, u64)> {
    let input = usage["prompt_tokens"].as_u64()?;
    let output = usage["completion_tokens"].as_u64()?;
    if input > route.pricing.window.into()
        || output > route.max_tokens.into()
        || input + output != usage["total_tokens"].as_u64()?
    {
        return None;
    }
    Some((input + output, route.pricing.cost_nano_usd(input, output)?))
}
