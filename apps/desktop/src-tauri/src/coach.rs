use crate::{
    Service,
    board::{id, number},
};
use adapters::{CancellationToken, Coach, Library};
use agent_runtime::{Activity, Idea, Intent, Language, Question, Reply, Request, Session, Stage};
use plugins::{Capability, Error, LineId, Registry, Tool};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;
use tokio::sync::Mutex;
use ts_rs::TS;
mod examples;
mod history;
pub(super) mod lesson;
pub(super) use history::Archive;
#[cfg(test)]
pub use history::{BranchInfo, Message};

#[cfg(all(test, unix))]
mod tests;

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CoachInput {
    session: String,
    request: u32,
    revision: String,
    library: String,
    branch: Option<String>,
    english: bool,
    account: Option<String>,
    action: CoachAction,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum CoachAction {
    Examples(String),
    Example(String),
    Guide(lesson::Guide),
    History,
    Resume(String),
    Fork(String),
    Loss,
    Explain {
        english: bool,
    },
    Seek {
        card: u32,
        sequence: String,
        overlay: String,
        run: String,
        steps: u32,
    },
    Progress,
    Cancel,
}

#[derive(Serialize, TS)]
pub struct CoachReply {
    session: String,
    request: u32,
    revision: String,
    events: Vec<Event>,
    result: CoachOutcome,
    archive: Option<Archive>,
}

#[derive(Clone, Serialize, TS)]
pub struct Event {
    sequence: String,
    millis: String,
    stage: Cue,
}

#[derive(Clone, Serialize, TS)]
pub enum Cue {
    Tool(String),
    Analysis,
    Nodes(String),
    Model,
    Repair,
    Tokens(Option<String>),
    Validate,
    Fallback,
    Finished,
    Interrupted,
}

impl From<Activity> for Event {
    fn from(a: Activity) -> Self {
        Self {
            sequence: a.sequence.to_string(),
            millis: a.elapsed.as_millis().to_string(),
            stage: match a.stage {
                Stage::Tool(name) => Cue::Tool(name.into()),
                Stage::Analysis => Cue::Analysis,
                Stage::Evidence { nodes } => Cue::Nodes(nodes.to_string()),
                Stage::Model { repair: false } => Cue::Model,
                Stage::Model { repair: true } => Cue::Repair,
                Stage::Usage(d) => Cue::Tokens(d.total_tokens().map(|n| n.to_string())),
                Stage::Validate => Cue::Validate,
                Stage::Fallback => Cue::Fallback,
                Stage::Finished(Ok(())) => Cue::Finished,
                Stage::Finished(Err(_)) => Cue::Interrupted,
            },
        }
    }
}

#[derive(Serialize, TS)]
pub enum CoachOutcome {
    Examples(Vec<crate::memories::MemoryRow>),
    Takeaway(String),
    Lesson(Box<lesson::Question>),
    Illegal,
    History,
    Busy,
    Stale,
    Cancelled,
    Timeout,
    Failed,
    Metadata,
    ChooseAccount,
    NoLoss,
    SelectEngine,
    Progress,
    Restored,
    Opened {
        revision: String,
        white: bool,
        utc: String,
    },
    Card {
        overlay: String,
        run: String,
        length: u32,
        san: String,
        uci: String,
        compare: Option<bool>,
        predict: Option<bool>,
    },
    Frame {
        sequence: String,
        steps: u32,
        fen: String,
        san: String,
        uci: String,
    },
}

impl From<Result<Reply, Error>> for CoachOutcome {
    fn from(result: Result<Reply, Error>) -> Self {
        match result {
            Ok(Reply::ChooseAccount) => Self::ChooseAccount,
            Ok(Reply::NoLoss) => Self::NoLoss,
            Ok(Reply::Opened {
                board,
                is_white,
                started_utc,
            }) => Self::Opened {
                revision: board.revision.to_string(),
                white: is_white,
                utc: started_utc.to_string(),
            },
            Ok(Reply::Card { overlay, plan }) => Self::Card {
                overlay: overlay.overlay_id.to_string(),
                run: overlay.line_id.run_id.to_string(),
                length: overlay.length as u32,
                san: overlay.arrow.san,
                uci: overlay.arrow.uci,
                compare: plan.as_ref().map(|p| p.idea == Idea::ComparePositions),
                predict: plan.map(|p| p.question == Question::PredictReply),
            },
            Ok(Reply::Playback(frame)) => match frame.last_move {
                None => Self::Restored,
                Some(arrow) => Self::Frame {
                    sequence: frame.sequence.to_string(),
                    steps: frame.steps as u32,
                    fen: frame.fen,
                    san: arrow.san,
                    uci: arrow.uci,
                },
            },
            Err(Error::Cancelled) => Self::Cancelled,
            Err(Error::Timeout) => Self::Timeout,
            Err(Error::IncompleteMetadata) => Self::Metadata,
            Err(Error::Stale | Error::NoBoard) => Self::Stale,
            Err(_) => Self::Failed,
        }
    }
}

#[derive(Default)]
pub struct Host {
    state: Mutex<Option<Dialogue>>,
    active: std::sync::Mutex<Option<Active>>,
}

struct Active {
    session: String,
    request: u32,
    stop: CancellationToken,
    events: Vec<Event>,
}

struct Dialogue {
    owner: String,
    account: Option<i64>,
    key: NonZeroU64,
    session: Session,
    card: Option<u32>,
    last: u32,
    wait: Option<lesson::Handle>,
}

impl Dialogue {
    fn new(input: &CoachInput, account: Option<i64>) -> Result<Self, ()> {
        let key = NonZeroU64::new(input.request.into()).ok_or(())?;
        let registry = Registry::new(
            key,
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
        .map_err(|_| ())?;
        Ok(Self {
            owner: input.session.clone(),
            account,
            key,
            session: Session::new(key, account, registry),
            card: None,
            last: 0,
            wait: None,
        })
    }

    fn intent(&self, action: &CoachAction) -> Result<Intent, ()> {
        match action {
            CoachAction::Loss => Ok(Intent::LastRapidLoss),
            CoachAction::Explain { english } => Ok(Intent::Explain(if *english {
                Language::English
            } else {
                Language::Russian
            })),
            CoachAction::Seek {
                card,
                sequence,
                overlay,
                run,
                steps,
            } if Some(*card) == self.card => Ok(Intent::Seek {
                sequence: id(sequence)? as u64,
                overlay: id(overlay)? as u64,
                line: LineId {
                    run_id: id(run)?,
                    pv: 1,
                },
                steps: *steps as usize,
            }),
            _ => Err(()),
        }
    }
}

impl Host {
    pub async fn reset(&self) {
        self.state.lock().await.take();
    }

    fn control(&self, input: &CoachInput, events: &mut Vec<Event>) -> CoachOutcome {
        let active = self.active.lock().unwrap();
        let Some(job) = active
            .as_ref()
            .filter(|a| a.session == input.session && a.request == input.request)
        else {
            return CoachOutcome::Stale;
        };
        if matches!(input.action, CoachAction::Cancel) {
            job.stop.cancel();
        }
        events.clone_from(&job.events);
        CoachOutcome::Progress
    }
}

impl Service {
    pub async fn turn(&self, db: &Library, input: CoachInput) -> Result<CoachReply, ()> {
        if !(1..=64).contains(&input.session.len()) || input.request == 0 {
            return Err(());
        }
        let mut events = vec![];
        let mut archive = None;
        let result = if matches!(input.action, CoachAction::Cancel | CoachAction::Progress) {
            self.coach.control(&input, &mut events)
        } else {
            self.run_turn(db, &input, &mut events, &mut archive).await?
        };
        Ok(CoachReply {
            session: input.session,
            request: input.request,
            revision: input.revision,
            events,
            result,
            archive,
        })
    }

    async fn run_turn(
        &self,
        db: &Library,
        input: &CoachInput,
        events: &mut Vec<Event>,
        archive: &mut Option<Archive>,
    ) -> Result<CoachOutcome, ()> {
        let revision = number(&input.revision)?;
        number(&input.library)?;
        input.branch.as_deref().map(id).transpose()?;
        let account = input.account.as_deref().map(id).transpose()?;
        let Ok(selected) = self.selected.try_lock() else {
            return Ok(CoachOutcome::Busy);
        };
        let mut state = self.coach.state.lock().await;
        if state
            .as_ref()
            .is_some_and(|s| s.owner == input.session && input.request <= s.last)
        {
            return Ok(CoachOutcome::Stale);
        }
        if state
            .as_ref()
            .is_none_or(|s| s.owner != input.session || s.account != account)
        {
            if matches!(input.action, CoachAction::Seek { .. }) {
                return Ok(CoachOutcome::Stale);
            }
            *state = Some(Dialogue::new(input, account)?);
        }
        let dialogue = state.as_mut().ok_or(())?;
        dialogue.last = input.request;
        if matches!(
            input.action,
            CoachAction::Examples(_) | CoachAction::Example(_)
        ) {
            return examples::run(db, input, dialogue).await;
        }
        if let CoachAction::Guide(action) = &input.action {
            let queue = selected
                .as_ref()
                .filter(|s| s.session == input.session)
                .map(|s| &s.queue);
            let stop = self.accounts.shutdown.child_token();
            *self.coach.active.lock().unwrap() = Some(Active {
                session: input.session.clone(),
                request: input.request,
                stop: stop.clone(),
                events: vec![],
            });
            let result = action.run(db, input, dialogue, archive, queue, &stop).await;
            self.coach.active.lock().unwrap().take();
            return Ok(result.unwrap_or_else(lesson::failure));
        }
        if matches!(
            input.action,
            CoachAction::History | CoachAction::Resume(_) | CoachAction::Fork(_)
        ) {
            return history::browse(db, input, dialogue, archive).await;
        }
        let Ok(intent) = dialogue.intent(&input.action) else {
            return Ok(CoachOutcome::Stale);
        };
        let engine = selected
            .as_ref()
            .filter(|s| s.session == input.session)
            .map(|s| (&s.queue, engine::Settings::default(), 20_000));
        if matches!(intent, Intent::Explain(_)) && engine.is_none() {
            return Ok(CoachOutcome::SelectEngine);
        }
        let local = self.accounts.models.explanation().await;
        let services = Coach {
            library: db,
            engine,
            local: local.as_ref().map(|(s, r)| (s, r)),
        };
        let request = Request {
            session: dialogue.key,
            id: input.request.into(),
            revision,
            intent,
        };
        let stop = self.accounts.shutdown.child_token();
        let active = &self.coach.active;
        *active.lock().unwrap() = Some(Active {
            session: input.session.clone(),
            request: input.request,
            stop: stop.clone(),
            events: vec![],
        });
        let result = dialogue
            .session
            .run(request, db, &services, &stop, |a| {
                if let Some(job) = active.lock().unwrap().as_mut() {
                    job.events.push(a.into());
                }
            })
            .await;
        *events = active.lock().unwrap().take().ok_or(())?.events;
        let outcome = CoachOutcome::from(result);
        *archive = history::save(db, input, &outcome).await;
        match outcome {
            CoachOutcome::Card { .. } => dialogue.card = Some(input.request),
            CoachOutcome::Opened { .. } | CoachOutcome::Restored => dialogue.card = None,
            _ => (),
        }
        Ok(outcome)
    }
}
