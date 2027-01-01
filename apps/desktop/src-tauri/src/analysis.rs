use crate::review::{MoveReport, ReviewPass};
use adapters::Library;
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request, Score, Settings};
use game_library::{BoardView, WorkspaceStore};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::sync::Mutex;
use ts_rs::TS;
mod remembered;

#[derive(Default)]
pub struct Service {
    pub preference: std::sync::OnceLock<PathBuf>,
    restored: Mutex<(String, bool)>,
    pub coach: crate::coach::Host,
    pub accounts: crate::accounts::Accounts,
    pub selected: Mutex<Option<Selection>>,
    active: Mutex<Option<(String, String, CancellationToken)>>,
}

pub struct Selection {
    pub session: String,
    id: String,
    pub queue: Queue,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct EngineInput {
    session: String,
    request: String,
    revision: String,
    action: EngineAction,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum EngineAction {
    Compare {
        node: String,
        checkpoint: String,
    },
    Report,
    Select {
        english: bool,
    },
    Cancel {
        target: String,
    },
    Analyze {
        pass: Option<ReviewPass>,
        selection: String,
        nodes: u32,
        threads: u32,
        hash: u32,
        multipv: u32,
    },
}

#[derive(Serialize, TS)]
pub struct EngineReply {
    session: String,
    request: String,
    revision: String,
    result: EngineResult,
}

#[derive(Serialize, TS)]
pub enum EngineResult {
    Comparison(Box<crate::diff::Comparison>),
    Report(MoveReport),
    Selected,
    Cancelled,
    Busy,
    Stale,
    Reselect,
    Terminal,
    Failed,
    Complete {
        id: Option<String>,
        cached: bool,
        name: String,
        white: bool,
        depth: u16,
        nodes: String,
        lines: Vec<EngineLine>,
    },
}

#[derive(Serialize, TS)]
pub struct EngineLine {
    score: EngineScore,
    moves: Vec<String>,
    san: Vec<String>,
}

#[derive(Serialize, TS)]
pub enum EngineScore {
    Cp(i32),
    Mate(i32),
}

impl From<Score> for EngineScore {
    fn from(score: Score) -> Self {
        match score {
            Score::Centipawns(cp) => Self::Cp(cp),
            Score::Mate(moves) => Self::Mate(moves),
        }
    }
}

impl From<Error> for EngineResult {
    fn from(error: Error) -> Self {
        match error {
            Error::Terminal => Self::Terminal,
            Error::Cancelled => Self::Cancelled,
            Error::Executable | Error::Cleanup => Self::Reselect,
            _ => Self::Failed,
        }
    }
}

impl EngineLine {
    fn replay(
        root: &chess_core::PositionSnapshot,
        line: engine::Variation,
    ) -> Result<Self, EngineResult> {
        let mut position = root.clone();
        let mut san = Vec::with_capacity(line.moves.len());
        for uci in &line.moves {
            let (next, notation) = position.play_uci(uci).map_err(|_| EngineResult::Failed)?;
            san.push(notation.san);
            position = next;
        }
        Ok(Self {
            score: line.score.into(),
            moves: line.moves,
            san,
        })
    }
}

impl EngineResult {
    fn complete(
        root: &chess_core::PositionSnapshot,
        evidence: engine::Evidence,
        id: Option<String>,
        cached: bool,
    ) -> Result<Self, Self> {
        let iteration = evidence.iteration;
        Ok(Self::Complete {
            id,
            cached,
            name: evidence.engine.name,
            white: evidence.white_to_move,
            depth: iteration.depth,
            nodes: iteration.nodes.to_string(),
            lines: iteration
                .lines
                .into_iter()
                .map(|line| EngineLine::replay(root, line))
                .collect::<Result<_, _>>()?,
        })
    }
}

async fn snapshot(db: &Library, revision: &str) -> Result<BoardView, EngineResult> {
    db.workspace(None)
        .await
        .map_err(|_| EngineResult::Failed)?
        .view
        .filter(|view| view.revision.to_string() == revision)
        .ok_or(EngineResult::Stale)
}

impl Service {
    pub async fn restore_engine(&self, db: &Library, session: &str) -> Option<String> {
        let mut restored = self.restored.lock().await;
        if restored.0 != session {
            let mut selected = self.selected.lock().await;
            *restored = (session.into(), false);
            let file = self.preference.get()?;
            let queue = remembered::load(file, db).await?;
            *selected = Some(self.install(session, session, queue).await);
            restored.1 = true;
        }
        restored.1.then(|| restored.0.clone())
    }

    async fn install(&self, session: &str, id: &str, queue: Queue) -> Selection {
        self.accounts
            .quick
            .install(session.into(), queue.clone())
            .await;
        self.coach.reset().await;
        Selection {
            session: session.into(),
            id: id.into(),
            queue,
        }
    }

    pub(crate) async fn execute(
        &self,
        db: &Library,
        input: &EngineInput,
        choose: impl Future<Output = Result<PathBuf, EngineResult>>,
    ) -> Result<EngineResult, EngineResult> {
        if let EngineAction::Cancel { target } = &input.action {
            if let Some((session, request, token)) = self.active.lock().await.as_ref()
                && session == &input.session
                && request == target
            {
                token.cancel();
            }
            return Ok(EngineResult::Cancelled);
        }
        if let EngineAction::Compare { node, checkpoint } = &input.action {
            let view = snapshot(db, &input.revision).await?;
            return crate::diff::read(db, view, node, checkpoint).await;
        }
        if matches!(input.action, EngineAction::Report) {
            let view = snapshot(db, &input.revision).await?;
            return report(db, &input.revision, view.record).await;
        }
        let mut selected = self.selected.try_lock().map_err(|_| EngineResult::Busy)?;
        let EngineAction::Analyze {
            pass,
            selection,
            nodes,
            threads,
            hash,
            multipv,
        } = &input.action
        else {
            // Selection is revision-scoped even on the unsaved board.
            let state = db.workspace(None).await.map_err(|_| EngineResult::Failed)?;
            if state.revision.to_string() != input.revision {
                return Err(EngineResult::Stale);
            }
            let path = choose.await?;
            if !path.is_absolute() {
                return Err(EngineResult::Reselect);
            }
            let executable = path.canonicalize().map_err(|_| EngineResult::Reselect)?;
            let installation = Installation {
                executable: executable.clone(),
                networks: vec![],
            };
            let queue = Queue::pinned(installation, db.engine_cache(), 16, 512).await?;
            if let Some(file) = self.preference.get() {
                remembered::save(file, executable, &queue).map_err(|_| EngineResult::Failed)?;
            }
            *selected = Some(self.install(&input.session, &input.request, queue).await);
            return Ok(EngineResult::Selected);
        };
        let installed = selected
            .as_ref()
            .filter(|s| s.session == input.session && s.id == *selection)
            .ok_or(EngineResult::Reselect)?;
        let job = Request {
            settings: Settings {
                threads: *threads,
                hash_mib: *hash,
                multipv: *multipv,
            },
            nodes: u64::from(*nodes),
            ..Request::default()
        };
        let token = CancellationToken::new();
        *self.active.lock().await =
            Some((input.session.clone(), input.request.clone(), token.clone()));
        let result = analyze(
            db,
            &input.revision,
            &installed.queue,
            job,
            &token,
            pass.as_ref(),
        )
        .await;
        *self.active.lock().await = None;
        result
    }

    pub async fn handle(
        &self,
        db: &Library,
        input: EngineInput,
        window: tauri::WebviewWindow,
    ) -> Result<EngineReply, ()> {
        if [&input.request, &input.session]
            .iter()
            .any(|id| id.is_empty() || id.len() > 64)
        {
            return Err(());
        }
        let english = matches!(input.action, EngineAction::Select { english: true });
        let result = self
            .execute(db, &input, choose(window, english))
            .await
            .unwrap_or_else(|e| e);
        Ok(EngineReply {
            session: input.session,
            request: input.request,
            revision: input.revision,
            result,
        })
    }
}

async fn report(db: &Library, revision: &str, record: i64) -> Result<EngineResult, EngineResult> {
    let report = db.review_report(record).await?;
    snapshot(db, revision).await?;
    Ok(EngineResult::Report(report.into()))
}

async fn analyze(
    db: &Library,
    revision: &str,
    queue: &Queue,
    mut job: Request,
    token: &CancellationToken,
    pass: Option<&ReviewPass>,
) -> Result<EngineResult, EngineResult> {
    if let Some(pass) = pass {
        let view = snapshot(db, revision).await?;
        db.review_pass(
            view.record,
            queue,
            pass.resolve()?,
            job.settings,
            job.nodes,
            token,
        )
        .await?;
        return report(db, revision, view.record).await;
    }
    let state = db.workspace(None).await.map_err(|_| EngineResult::Failed)?;
    if state.revision.to_string() != revision {
        return Err(EngineResult::Stale);
    }
    let saved = state.view.is_some();
    job.line = if let Some(view) = state.view {
        view.replay().ok_or(EngineResult::Failed)?
    } else {
        let view = state.temporary.ok_or(EngineResult::Stale)?;
        crate::board::temporary_line(&view).ok_or(EngineResult::Failed)?
    };
    let root = job.line.current().clone();
    let result = if saved {
        queue
            .submit(Priority::Interactive, job, token)
            .await
            .map(|run| (run.evidence, Some(run.id.to_string()), run.cached))
    } else {
        queue
            .evaluate_unsaved(job, token)
            .await
            .map(|e| (e, None, false))
    };
    let current = db.workspace(None).await.map_err(|_| EngineResult::Failed)?;
    if current.revision != state.revision {
        return Err(EngineResult::Stale);
    }
    let (evidence, id, cached) = result?;
    EngineResult::complete(&root, evidence, id, cached)
}

#[cfg(target_os = "linux")]
async fn choose(window: tauri::WebviewWindow, english: bool) -> Result<PathBuf, EngineResult> {
    use gtk::{Dialog, DialogFlags, Entry, Label, ResponseType, prelude::*};
    let (send, receive) = tokio::sync::oneshot::channel();
    let parent = window.clone();
    window.run_on_main_thread(move || {
        let Ok(parent) = parent.gtk_window() else { return };
        let (prompt, cancel, trust) = if english {
            ("Absolute path to a trusted Stockfish executable with embedded weights only.\nTempo will remember this file. Analysis runs it with your permissions.", "Cancel", "Trust this program")
        } else {
            ("Полный путь к доверенному Stockfish со встроенными весами.\nTempo запомнит файл. При анализе он запустится с вашими правами.", "Отмена", "Доверять программе")
        };
        let dialog = Dialog::with_buttons(Some("Stockfish"), Some(&parent), DialogFlags::MODAL, &[(cancel, ResponseType::Cancel), (trust, ResponseType::Accept)]);
        let entry = Entry::new();
        entry.set_placeholder_text(Some("/usr/games/stockfish"));
        let label = Label::new(Some(prompt));
        label.set_mnemonic_widget(Some(&entry));
        dialog.content_area().add(&label);
        dialog.content_area().add(&entry);
        dialog.show_all();
        entry.grab_focus();
        let send = std::cell::RefCell::new(Some(send));
        dialog.connect_response(move |dialog, response| {
            if let Some(send) = send.take() {
                let path = (response == ResponseType::Accept).then(|| PathBuf::from(entry.text().as_str()));
                let _ = send.send(path);
            }
            if response != ResponseType::DeleteEvent {
                dialog.close();
            }
        });
    }).map_err(|_| EngineResult::Failed)?;
    receive
        .await
        .map_err(|_| EngineResult::Failed)?
        .ok_or(EngineResult::Cancelled)
}

#[cfg(not(target_os = "linux"))]
async fn choose(_: tauri::WebviewWindow, _: bool) -> Result<PathBuf, EngineResult> {
    Err(EngineResult::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::handle;
    use game_library::BoardAction;
    use serde_json::json;

    #[test]
    fn engine_line_preserves_uci_and_replays_san_from_the_selected_position() {
        let (root, _) = chess_core::PositionSnapshot::default()
            .play_uci("e2e4")
            .unwrap();
        let line = |reply: &str| engine::Variation {
            score: Score::Centipawns(-20),
            wdl: None,
            moves: vec![reply.into(), "g1f3".into()],
        };
        let legal = EngineLine::replay(&root, line("c7c5")).ok().unwrap();
        assert_eq!(legal.san, ["c5", "Nf3"]);
        assert_eq!(legal.moves, ["c7c5", "g1f3"]);
        assert!(EngineLine::replay(&root, line("e2e4")).is_err());
    }

    #[tokio::test]
    async fn restore_only_the_unchanged_native_selection() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        let file = dir.path().join("stockfish.json");
        let path = dir.path().join("engine");
        std::fs::write(&path, "trusted").unwrap();
        let launch = || {
            let service = Service::default();
            service.preference.set(file.clone()).unwrap();
            service
        };
        let original = launch();
        assert!(original.restore_engine(&db, "first").await.is_none());
        let input = EngineInput {
            session: "first".into(),
            request: "select".into(),
            revision: db.workspace(None).await.unwrap().revision.to_string(),
            action: EngineAction::Select { english: false },
        };
        assert!(matches!(
            original
                .execute(&db, &input, async { Ok(path.clone()) })
                .await,
            Ok(EngineResult::Selected)
        ));
        let restarted = launch();
        assert_eq!(
            restarted.restore_engine(&db, "second").await.as_deref(),
            Some("second")
        );
        assert_eq!(
            restarted.selected.lock().await.as_ref().unwrap().session,
            "second"
        );
        std::fs::write(&path, "changed").unwrap();
        assert!(launch().restore_engine(&db, "third").await.is_none());
        std::fs::remove_file(path).unwrap();
        assert!(launch().restore_engine(&db, "fourth").await.is_none());
        std::fs::write(&file, "bad json").unwrap();
        assert!(launch().restore_engine(&db, "fifth").await.is_none());
    }

    #[tokio::test]
    async fn selection_on_the_default_board_checks_revision_without_granting_review() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        let service = Service::default();
        let mut input = EngineInput {
            session: "local".into(),
            request: "choose".into(),
            revision: "1".into(),
            action: EngineAction::Select { english: false },
        };
        assert!(matches!(
            service
                .execute(&db, &input, async { panic!("stale prompt") })
                .await,
            Err(EngineResult::Stale)
        ));
        input.revision = "0".into();
        assert!(matches!(
            service
                .execute(&db, &input, async { Err(EngineResult::Cancelled) })
                .await,
            Err(EngineResult::Cancelled)
        ));
        assert!(matches!(snapshot(&db, "0").await, Err(EngineResult::Stale)));
    }

    #[tokio::test]
    async fn only_native_selection_and_current_verified_history_are_accepted() {
        assert!(
            serde_json::from_value::<EngineAction>(json!({
                "Select":{"english":false,"path":"/untrusted"}
            }))
            .is_err()
        );
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        handle(
            &db,
            serde_json::from_value(json!({
                "request":"import", "session":"local", "revision":"0",
                "source":{"kind":"Manual","label":"test","raw":"e4 e5"}
            }))
            .unwrap(),
        )
        .await
        .unwrap();
        db.workspace(Some((
            0,
            BoardAction::Open {
                game: 1,
                record: None,
            },
        )))
        .await
        .unwrap();
        db.workspace(Some((1, BoardAction::Forward))).await.unwrap();
        db.workspace(Some((2, BoardAction::Play("c7c5".into()))))
            .await
            .unwrap();
        assert!(matches!(snapshot(&db, "2").await, Err(EngineResult::Stale)));
        let mut view = snapshot(&db, "3").await.ok().unwrap();
        let line = view.replay().unwrap();
        assert_eq!(line.moves()[0].uci, "e2e4");
        assert_eq!(line.moves()[1].uci, "c7c5");
        view.path[2].san = Some("e5".into());
        assert!(view.replay().is_none());
        let service = Service::default();
        let report = super::report(&db, "3", view.record).await.ok().unwrap();
        let wire = serde_json::to_value(report).unwrap();
        assert_eq!(wire["Report"]["white"], json!([0, 1]));
        assert_eq!(wire["Report"]["plies"][1]["uci"], "e7e5");
        assert_eq!(wire["Report"]["plies"][1]["decision"], "Pending");
        assert!(matches!(
            super::report(&db, "2", view.record).await,
            Err(EngineResult::Stale)
        ));
        assert!(
            ReviewPass::Refresh { node: "h:1".into() }
                .resolve()
                .is_err()
        );
        let input = EngineInput {
            session: "local".into(),
            request: "choose".into(),
            revision: "3".into(),
            action: EngineAction::Select { english: false },
        };
        assert!(matches!(
            service
                .execute(&db, &input, async { Ok("stockfish".into()) })
                .await,
            Err(EngineResult::Reselect)
        ));
        assert!(matches!(
            service
                .execute(&db, &input, async { Err(EngineResult::Cancelled) })
                .await,
            Err(EngineResult::Cancelled)
        ));
        assert!(service.selected.lock().await.is_none());
    }
}
