use super::{Archive, CoachInput, CoachOutcome, Dialogue, id, number};
use crate::diff::Observation;
use adapters::{LessonFeedback, LessonHint, Library, Wait};
use analysis::{Assessment, MoveFacts};
use engine::{CancellationToken, Error, Queue};
use game_library::NodeRef;
use memory::dialogue::{Action, Exchange, Revisions, SessionStore};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(PartialEq)]
pub(super) struct Handle {
    branch: i64,
    board: i64,
    token: i64,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum Guide {
    Start {
        record: String,
        node: String,
        checkpoint: String,
    },
    Update {
        wait: String,
        stage: u8,
        step: Step,
    },
}

#[derive(Deserialize, TS)]
pub enum Step {
    Hint,
    Try(String),
    Save(String),
    Exit,
}

#[derive(Serialize, TS)]
pub struct Question {
    revision: String,
    wait: String,
    stage: u8,
    hint: Option<String>,
    fen: String,
    white: bool,
    legal: Vec<String>,
    feedback: Option<Feedback>,
}

#[derive(Serialize, TS)]
pub struct Feedback {
    accepted: Option<bool>,
    source_loss: Option<u16>,
    trial_loss: Option<u16>,
    source: LessonLine,
    trial: LessonLine,
    best: LessonLine,
}

#[derive(Serialize, TS)]
pub struct LessonLine {
    run: String,
    pv: usize,
    frames: Vec<(String, String)>,
    facts: Vec<Observation>,
}

fn line(m: &MoveFacts) -> Result<LessonLine, Error> {
    let mut position = m.board.before.position.clone();
    let moves = m.witness.as_ref().map_or_else(
        || std::slice::from_ref(&m.board.played),
        |w| w.line.as_slice(),
    );
    let mut frames = Vec::new();
    for step in moves {
        let (next, played) = position.play_uci(&step.uci).map_err(|_| Error::Storage)?;
        frames.push((played.san, next.fen()));
        position = next;
    }
    Ok(LessonLine {
        run: m.run_id.to_string(),
        pv: m.pv_index + 1,
        frames,
        facts: m.board.changes.iter().take(3).map(Into::into).collect(),
    })
}

fn feedback(f: LessonFeedback<'_>) -> Result<Feedback, Error> {
    let loss = |assessment: &Assessment| match assessment {
        Assessment::Verified { loss_bp, .. } => Some(*loss_bp),
        _ => None,
    };
    Ok(Feedback {
        accepted: f.attempt.review.assessment.lesson_accepted(),
        trial_loss: loss(&f.attempt.review.assessment),
        source_loss: loss(&f.source.review.assessment),
        source: line(&f.source.played)?,
        trial: line(&f.attempt.played)?,
        best: line(f.source.alternative.as_ref().unwrap_or(&f.source.played))?,
    })
}

fn hint(wait: &Wait<'_>) -> (u8, Option<String>) {
    match wait.hint() {
        LessonHint::Hidden => (0, None),
        LessonHint::Origin(s) => (1, Some(s.into())),
        LessonHint::Move(s) => (2, Some(s.into())),
    }
}

fn question(wait: &Wait<'_>, feedback: Option<Feedback>) -> CoachOutcome {
    let position = wait.position();
    let (stage, hint) = hint(wait);
    CoachOutcome::Lesson(Box::new(Question {
        revision: wait.board_revision().to_string(),
        wait: wait.id().to_string(),
        stage,
        hint,
        fen: position.fen(),
        white: position.white_to_move(),
        legal: position.legal_moves().into_iter().map(|m| m.uci).collect(),
        feedback,
    }))
}

pub(super) async fn resume(
    db: &Library,
    branch: i64,
    board: i64,
    dialogue: &mut Dialogue,
) -> Result<CoachOutcome, Error> {
    dialogue.wait = None;
    let Some(wait) = db.resume_wait(branch, board).await? else {
        return Ok(CoachOutcome::History);
    };
    let saved = wait.feedback().await?.map(feedback).transpose()?;
    dialogue.wait = Some(Handle {
        branch,
        board,
        token: wait.id(),
    });
    Ok(question(&wait, saved))
}

pub(super) fn failure(error: Error) -> CoachOutcome {
    match error {
        Error::Busy => CoachOutcome::Stale,
        Error::Executable => CoachOutcome::SelectEngine,
        Error::Cancelled => CoachOutcome::Cancelled,
        Error::Timeout => CoachOutcome::Timeout,
        _ => CoachOutcome::Failed,
    }
}

fn key(value: &str) -> Result<i64, Error> {
    id(value).map_err(|_| Error::Busy)
}

impl Guide {
    pub(super) async fn run(
        &self,
        db: &Library,
        input: &CoachInput,
        dialogue: &mut Dialogue,
        archive: &mut Option<Archive>,
        queue: Option<&Queue>,
        stop: &CancellationToken,
    ) -> Result<CoachOutcome, Error> {
        let board = key(&input.revision)?;
        let branch = input.branch.as_deref().map(key).transpose()?;
        match self {
            Self::Start {
                record,
                node,
                checkpoint,
            } => {
                queue.ok_or(Error::Executable)?;
                let Some(NodeRef::Source(after)) = NodeRef::parse(node) else {
                    return Err(Error::Busy);
                };
                let lesson = db
                    .lesson(board, key(record)?, after, key(checkpoint)?)
                    .await?;
                let revisions = Revisions {
                    board,
                    library: number(&input.library).map_err(|_| Error::Busy)?,
                };
                let (player, coach) = if input.english {
                    (
                        "Why did the position change?",
                        "What would you play here? Predict the reply.",
                    )
                } else {
                    (
                        "Почему изменилась позиция?",
                        "Как бы вы сыграли здесь? Предскажите ответ соперника.",
                    )
                };
                let exchange = Exchange {
                    player: player.into(),
                    coach: coach.into(),
                };
                let action = match branch {
                    None => Action::Start(exchange),
                    Some(branch) => Action::Append { branch, exchange },
                };
                let saved = db
                    .dialogue(revisions, action)
                    .await
                    .map_err(|_| Error::Storage)?
                    .ok_or(Error::Busy)?;
                let branch = saved.branch.id;
                let revision = saved.revisions.library;
                *archive = Some(saved.into());
                dialogue.card = None;
                let wait = lesson.start_wait(branch, revision).await?;
                dialogue.wait = Some(Handle {
                    branch,
                    board,
                    token: wait.id(),
                });
                Ok(question(&wait, None))
            }
            Self::Update { wait, stage, step } => {
                let branch = branch.ok_or(Error::Busy)?;
                let token = key(wait)?;
                if dialogue.wait
                    != Some(Handle {
                        branch,
                        board,
                        token,
                    })
                {
                    return Err(Error::Busy);
                }
                let mut wait = db.resume_wait(branch, board).await?.ok_or(Error::Busy)?;
                if wait.id() != token || hint(&wait).0 != *stage {
                    return Err(Error::Busy);
                }
                match step {
                    Step::Exit => {
                        wait.exit().await?;
                        dialogue.wait = None;
                        Ok(CoachOutcome::Restored)
                    }
                    Step::Hint => {
                        wait.reveal().await?;
                        Ok(question(&wait, None))
                    }
                    Step::Try(uci) => {
                        if uci.len() > 5 || wait.position().play_uci(uci).is_err() {
                            return Ok(CoachOutcome::Illegal);
                        }
                        let reply = wait
                            .submit(token, uci, queue.ok_or(Error::Executable)?, stop)
                            .await?;
                        Ok(question(&wait, Some(feedback(reply)?)))
                    }
                    Step::Save(text) => {
                        let id = wait
                            .save_takeaway(number(&input.library).map_err(|_| Error::Busy)?, text)
                            .await?;
                        Ok(CoachOutcome::Takeaway(id.to_string()))
                    }
                }
            }
        }
    }
}
