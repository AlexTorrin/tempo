use crate::accounts::Accounts;
use adapters::{ApiKey, CancellationToken, CloudPreview, LmStudio, OpenAi, Purpose};
use chess_core::PositionSnapshot;
use llm::{CloudRoute, Error, LocalRoute, ModelId, Pricing, Task};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub struct ModelInput {
    session: String,
    request: String,
    revision: String,
    action: ModelAction,
}

#[derive(Deserialize, TS)]
pub enum ModelAction {
    Read,
    Stop,
    Forget,
    Discover {
        address: String,
    },
    Probe {
        address: String,
        model: String,
        summary: bool,
        limit: u16,
    },
    Fund {
        explain: Option<Route>,
        summary: Option<Route>,
        cents: u32,
        key: Option<String>,
        save: bool,
    },
    Background(bool),
    Preview(bool),
    Approve,
}

#[derive(Deserialize, TS)]
pub struct Route {
    model: String,
    input: u32,
    output: u32,
    window: u32,
    limit: u16,
}
impl Route {
    fn parse(self) -> Result<CloudRoute, Error> {
        let route = CloudRoute {
            model: ModelId::parse(&self.model)?,
            max_tokens: self.limit,
            pricing: Pricing {
                input: self.input,
                output: self.output,
                window: self.window,
            },
        };
        route.reservation()?;
        Ok(route)
    }
}

#[derive(Serialize, TS, Default)]
pub enum ModelStatus {
    #[default]
    Ready,
    Found,
    Tested,
    Funded,
    Stopped,
    Forgotten,
    Stale,
    Invalid,
    Failed,
    Secret,
    Limit,
    Offline,
    Cancelled,
    Timeout,
}
impl From<Error> for ModelStatus {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidBudget
            | Error::InvalidEndpoint
            | Error::InvalidModel
            | Error::Unconfigured => Self::Invalid,
            Error::SecretUnavailable => Self::Secret,
            Error::SpendLimit => Self::Limit,
            Error::ConsentRequired => Self::Stale,
            Error::Offline => Self::Offline,
            Error::Cancelled => Self::Cancelled,
            Error::Timeout => Self::Timeout,
            _ => Self::Failed,
        }
    }
}

#[derive(Serialize, TS)]
pub struct Selection {
    address: String,
    model: String,
    mode: String,
    limit: u16,
}
#[derive(Serialize, TS)]
pub struct Preview {
    body: String,
    maximum: String,
}
#[derive(Default, Serialize, TS)]
pub struct ModelReply {
    session: String,
    request: String,
    revision: String,
    status: ModelStatus,
    models: Vec<String>,
    local: [Option<Selection>; 2],
    cloud: [Option<String>; 2],
    background: bool,
    remaining: Option<String>,
    preview: Option<Preview>,
    tokens: Option<String>,
    estimate: Option<String>,
    attempts: u8,
    elapsed: String,
}

#[derive(Default)]
pub struct Models {
    state: Mutex<State>,
    active: std::sync::Mutex<Option<CancellationToken>>,
}
#[derive(Default)]
struct State {
    revision: u64,
    local: [Option<(String, LocalRoute)>; 2],
    cloud: Option<OpenAi>,
    names: [Option<String>; 2],
    background: bool,
    preview: Option<(String, CloudPreview)>,
}

impl Models {
    pub async fn explanation(&self) -> Option<(LmStudio, llm::LocalRoutes)> {
        let state = self.state.try_lock().ok()?;
        let (address, route) = state.local[0].as_ref()?;
        Some((
            studio(address).ok()?,
            llm::LocalRoutes {
                explain: Some(LocalRoute {
                    model: route.model.clone(),
                    mode: route.mode,
                    max_tokens: route.max_tokens,
                }),
                summarize: None,
            },
        ))
    }

    fn cancel(&self) {
        if let Some(token) = self.active.lock().unwrap().as_ref() {
            token.cancel();
        }
    }
    pub async fn stop(&self) {
        self.cancel();
        self.state.lock().await.stop();
    }
    pub async fn offline(&self) {
        self.cancel();
        let mut state = self.state.lock().await;
        if let Some(api) = &state.cloud {
            api.set_online(false);
        }
        state.preview = None;
    }
    pub async fn handle(&self, accounts: &Accounts, input: ModelInput) -> Result<ModelReply, ()> {
        if [&input.request, &input.session]
            .iter()
            .any(|id| !(1..=80).contains(&id.len()))
        {
            return Err(());
        }
        let stop = matches!(input.action, ModelAction::Stop);
        let token = accounts.shutdown.child_token();
        let mut state = if stop {
            self.cancel();
            self.state.lock().await
        } else {
            let mut active = self.active.lock().unwrap();
            let guard = self.state.try_lock().map_err(|_| ())?;
            *active = Some(token.clone());
            guard
        };
        if accounts.shutdown.is_cancelled() {
            return Err(());
        }
        let mut reply = ModelReply {
            session: input.session,
            request: input.request,
            ..Default::default()
        };
        if !stop
            && !matches!(input.action, ModelAction::Read)
            && input.revision != state.revision.to_string()
        {
            reply.status = ModelStatus::Stale;
        } else {
            state.revision += 1;
            let start = std::time::Instant::now();
            let work = state.run(input.action, !accounts.offline(), &token, &mut reply);
            reply.status = tokio::select! { biased;
                ()=token.cancelled()=>ModelStatus::Cancelled,
                result=work=>result.unwrap_or_else(Into::into),
            };
            reply.elapsed = start.elapsed().as_millis().to_string();
        }
        self.active.lock().unwrap().take();
        state.fill(&mut reply);
        Ok(reply)
    }
}

impl State {
    fn fill(&self, reply: &mut ModelReply) {
        reply.revision = self.revision.to_string();
        reply.cloud = self.names.clone();
        reply.background = self.background;
        reply.remaining = self
            .cloud
            .as_ref()
            .map(|api| api.remaining_nano_usd().to_string());
        reply.local = self.local.each_ref().map(|slot| {
            slot.as_ref().map(|(address, route)| Selection {
                address: address.clone(),
                model: route.model.as_str().into(),
                mode: format!("{:?}", route.mode),
                limit: route.max_tokens,
            })
        });
    }
    fn stop(&mut self) {
        if let Some(api) = self.cloud.take() {
            api.stop();
        }
        self.names = Default::default();
        self.background = false;
        self.preview = None;
    }
    async fn run(
        &mut self,
        action: ModelAction,
        online: bool,
        token: &CancellationToken,
        reply: &mut ModelReply,
    ) -> Result<ModelStatus, Error> {
        use ModelAction as A;
        use ModelStatus as S;
        let previous = self.preview.take();
        match action {
            A::Read => Ok(S::Ready),
            A::Stop => {
                self.stop();
                Ok(S::Stopped)
            }
            A::Forget => {
                self.stop();
                ApiKey::forget().await?;
                Ok(S::Forgotten)
            }
            A::Discover { address } => {
                reply.models = studio(&address)?
                    .models(token)
                    .await?
                    .iter()
                    .map(|m| m.as_str().into())
                    .collect();
                Ok(S::Found)
            }
            A::Probe {
                address,
                model,
                summary,
                limit,
            } => {
                if !(1..=1024).contains(&limit) {
                    return Err(Error::InvalidBudget);
                }
                let model = ModelId::parse(&model)?;
                let probe = studio(&address)?.probe(&model, token).await?;
                reply.tokens = probe.total_tokens.map(|n| n.to_string());
                reply.attempts = probe.attempts;
                self.local[usize::from(summary)] = Some((
                    address,
                    LocalRoute {
                        model,
                        mode: probe.mode,
                        max_tokens: limit,
                    },
                ));
                Ok(S::Tested)
            }
            A::Fund {
                explain,
                summary,
                cents,
                key,
                save,
            } => {
                if self.cloud.is_some() || cents == 0 || (explain.is_none() && summary.is_none()) {
                    return Err(Error::InvalidBudget);
                }
                let explain = explain.map(Route::parse).transpose()?;
                let summary = summary.map(Route::parse).transpose()?;
                let names =
                    [&explain, &summary].map(|r| r.as_ref().map(|v| v.model.as_str().into()));
                let key = match key {
                    Some(value) => ApiKey::session(value)?,
                    None => ApiKey::load().await?,
                };
                if save {
                    key.save().await?;
                }
                let api = OpenAi::new(key, explain, summary, u64::from(cents) * 10_000_000)?;
                api.opt_in();
                self.cloud = Some(api);
                self.names = names;
                Ok(S::Funded)
            }
            A::Background(allowed) => {
                self.api()?.allow_background(allowed);
                self.background = allowed;
                Ok(S::Ready)
            }
            A::Preview(summary) => {
                let api = self.api()?;
                api.set_online(online);
                let task = if summary {
                    Task::Summarize
                } else {
                    Task::Explain
                };
                let preview =
                    api.preview(Purpose::Interactive, task, &PositionSnapshot::default())?;
                reply.preview = Some(Preview {
                    body: preview.body().into(),
                    maximum: preview.maximum_nano_usd().to_string(),
                });
                self.preview = Some((reply.session.clone(), preview));
                Ok(S::Ready)
            }
            A::Approve => {
                let (_, preview) = previous
                    .filter(|(owner, _)| owner == &reply.session)
                    .ok_or(Error::ConsentRequired)?;
                if !online {
                    return Err(Error::Offline);
                }
                let report = self.api()?.approve(preview, token).await?;
                reply.tokens = report.tokens.map(|n| n.to_string());
                reply.estimate = report.estimated_nano_usd.map(|n| n.to_string());
                reply.attempts = 1;
                report.draft?;
                Ok(S::Tested)
            }
        }
    }
    fn api(&self) -> Result<&OpenAi, Error> {
        self.cloud.as_ref().ok_or(Error::Unconfigured)
    }
}
fn studio(address: &str) -> Result<LmStudio, Error> {
    LmStudio::new(address.parse().map_err(|_| Error::InvalidEndpoint)?)
}

#[cfg(test)]
mod tests;
