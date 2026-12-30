//! Serial, host-directed coach turns. No model-selected capabilities.
mod plan;
use llm::Generation;
pub use plan::{Idea, Plan, Question};
use plugins::{
    BoardReader, Call, Error, Frame, GameTools, LineId, LineReader, Overlay, Registry, Snapshot,
};
use serde_json::json;
use std::{num::NonZeroU64, time::Duration};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

pub trait Services {
    fn analyze(
        &self,
        root: &Snapshot,
        stop: &CancellationToken,
    ) -> impl Future<Output = Result<Analysis, Error>> + Send;
    fn lines(&self, run: i64) -> Result<impl LineReader + Sync, Error>;
    fn explain(
        &self,
        context: &str,
        stop: &CancellationToken,
    ) -> impl Future<Output = Option<Generation>> + Send;
}

pub struct Analysis {
    pub run: i64,
    pub nodes: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Language {
    English,
    Russian,
}

#[derive(Clone, Copy, Debug)]
pub enum Intent {
    LastRapidLoss,
    Explain(Language),
    Seek {
        sequence: u64,
        overlay: u64,
        line: LineId,
        steps: usize,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub session: NonZeroU64,
    pub id: u64,
    pub revision: i64,
    pub intent: Intent,
}

#[derive(Debug)]
pub enum Reply {
    ChooseAccount,
    NoLoss,
    Opened {
        board: Snapshot,
        is_white: bool,
        started_utc: i64,
    },
    Card {
        overlay: Overlay,
        plan: Option<Plan>,
    },
    Playback(Frame),
}

#[derive(Debug)]
pub enum Stage {
    Tool(&'static str),
    Analysis,
    Evidence { nodes: u64 },
    Model { repair: bool },
    Usage(llm::Diagnostics),
    Validate,
    Fallback,
    Finished(Result<(), Error>),
}

#[derive(Debug)]
pub struct Activity {
    pub session: NonZeroU64,
    pub request: u64,
    pub sequence: u64,
    pub elapsed: Duration,
    pub stage: Stage,
}

pub struct Session {
    id: NonZeroU64,
    account: Option<i64>,
    last: u64,
    activity: u64,
    registry: Registry,
}

struct Turn<'a> {
    request: Request,
    start: Instant,
    sequence: u64,
    remaining: u8,
    report: &'a mut (dyn FnMut(Activity) + Send),
    stop: &'a CancellationToken,
}

impl Turn<'_> {
    fn emit(&mut self, stage: Stage) {
        self.sequence += 1;
        (self.report)(Activity {
            session: self.request.session,
            request: self.request.id,
            sequence: self.sequence,
            elapsed: self.start.elapsed(),
            stage,
        });
    }

    fn begin(&mut self, stage: Stage) -> Result<(), Error> {
        self.remaining = self.remaining.checked_sub(1).ok_or(Error::Timeout)?;
        self.emit(stage);
        if self.stop.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    fn call<'a>(&mut self, id: &'static str, arguments: &'a str) -> Result<Call<'a>, Error> {
        self.begin(Stage::Tool(id))?;
        Ok(Call {
            session: self.request.session,
            id,
            version: 1,
            arguments,
        })
    }

    async fn snapshot(
        &mut self,
        registry: &Registry,
        db: &impl BoardReader,
    ) -> Result<Snapshot, Error> {
        let revision = self.request.revision;
        let args = json!({"revision":revision}).to_string();
        registry
            .dispatch(self.call("board.snapshot", &args)?, revision, db, self.stop)
            .await
    }
}

impl Session {
    pub fn new(id: NonZeroU64, account: Option<i64>, registry: Registry) -> Self {
        Self {
            id,
            account,
            registry,
            last: 0,
            activity: 0,
        }
    }

    pub fn preview_sequence(&self) -> u64 {
        self.registry.preview_sequence()
    }

    pub async fn run(
        &mut self,
        request: Request,
        db: &(impl BoardReader + GameTools),
        services: &impl Services,
        cancel: &CancellationToken,
        mut report: impl FnMut(Activity) + Send,
    ) -> Result<Reply, Error> {
        if request.session != self.id {
            return Err(Error::Denied);
        }
        if request.id <= self.last {
            return Err(Error::Stale);
        }
        self.last = request.id;
        let stop = cancel.child_token();
        let mut turn = Turn {
            request,
            start: Instant::now(),
            sequence: self.activity,
            remaining: 8,
            report: &mut report,
            stop: &stop,
        };
        let result = bounded(request.intent, &stop, self.execute(&mut turn, db, services)).await;
        turn.emit(Stage::Finished(result.as_ref().map(|_| ()).map_err(|e| *e)));
        self.activity = turn.sequence;
        result
    }

    async fn execute(
        &mut self,
        turn: &mut Turn<'_>,
        db: &(impl BoardReader + GameTools),
        services: &impl Services,
    ) -> Result<Reply, Error> {
        match turn.request.intent {
            Intent::LastRapidLoss => self.open_loss(turn, db).await,
            Intent::Explain(language) => self.card(turn, db, services, language).await,
            Intent::Seek {
                sequence,
                overlay,
                line,
                steps,
            } => {
                let args = json!({"snapshotId":turn.request.revision,"sequence":sequence,
                    "overlayId":overlay,"lineId":line,"steps":steps})
                .to_string();
                self.registry
                    .play(turn.call("board.play", &args)?, db, turn.stop)
                    .await
                    .map(Reply::Playback)
            }
        }
    }

    async fn open_loss(&self, turn: &mut Turn<'_>, db: &impl GameTools) -> Result<Reply, Error> {
        let call = turn.call("games.search", r#"{"filter":"lastRapidLoss"}"#)?;
        let selection = match self
            .registry
            .search(call, self.account, db, turn.stop)
            .await
        {
            Err(Error::AmbiguousScope) => return Ok(Reply::ChooseAccount),
            Ok(None) => return Ok(Reply::NoLoss),
            Ok(Some(selection)) => selection,
            Err(error) => return Err(error),
        };
        let hit = selection.summary();
        let revision = turn.request.revision;
        let args = json!({"revision":revision,"gameId":hit.game_id,"recordId":hit.record_id,"sourceNodeId":hit.root_id}).to_string();
        let board = self
            .registry
            .open(
                turn.call("board.open", &args)?,
                revision,
                &selection,
                db,
                turn.stop,
            )
            .await?;
        Ok(Reply::Opened {
            board,
            is_white: hit.is_white,
            started_utc: hit.started_utc,
        })
    }

    async fn card(
        &mut self,
        turn: &mut Turn<'_>,
        db: &impl BoardReader,
        services: &impl Services,
        language: Language,
    ) -> Result<Reply, Error> {
        let root = turn.snapshot(&self.registry, db).await?;
        if !self.registry.manifests().any(|m| m.id == "board.annotate") {
            return Err(Error::Denied);
        }
        turn.begin(Stage::Analysis)?;
        let Analysis { run, nodes } = services.analyze(&root, turn.stop).await?;
        turn.emit(Stage::Evidence { nodes });
        let line = LineId { run_id: run, pv: 1 };
        let args = json!({"snapshotId":root.revision,"sequence":self.preview_sequence(),
            "factIds":[],"lineIds":[line]})
        .to_string();
        let pending = self
            .registry
            .prepare_annotation(
                turn.call("board.annotate", &args)?,
                &root,
                &services.lines(run)?,
                turn.stop,
            )
            .await?;
        let plan = plan::select(turn, services, pending.overlay(), language).await?;
        if turn.snapshot(pending.registry(), db).await? != root {
            return Err(Error::Stale);
        }
        Ok(Reply::Card {
            overlay: pending.publish(),
            plan,
        })
    }
}

async fn bounded(
    intent: Intent,
    stop: &CancellationToken,
    work: impl Future<Output = Result<Reply, Error>>,
) -> Result<Reply, Error> {
    let navigation = matches!(intent, Intent::LastRapidLoss);
    tokio::pin!(work);
    tokio::select! {
        biased;
        result = &mut work => result,
        _ = tokio::time::sleep(Duration::from_secs(60)) => {
            stop.cancel();
            // A navigation may already be committing. Preserve its authoritative result.
            if navigation {
                match work.await {
                    Err(Error::Cancelled) => Err(Error::Timeout),
                    result => result,
                }
            } else { Err(Error::Timeout) }
        }
        _ = stop.cancelled(), if !navigation => Err(Error::Cancelled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn deadline_stops_work_but_drains_navigation() {
        let stop = CancellationToken::new();
        let result = bounded(
            Intent::Explain(Language::English),
            &stop,
            std::future::pending(),
        )
        .await;
        assert_eq!(result.unwrap_err(), Error::Timeout);
        assert!(stop.is_cancelled());
        let stop = CancellationToken::new();
        let result = bounded(Intent::LastRapidLoss, &stop, async {
            stop.cancelled().await;
            Ok(Reply::NoLoss)
        })
        .await;
        assert!(matches!(result, Ok(Reply::NoLoss)));
    }
}
