use super::{CoachAction, CoachInput, CoachOutcome, Dialogue, Library, id, number};
use memory::dialogue::{Action, Branch, Conversation, Exchange, Revisions, SessionStore};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub enum Archive {
    List(Vec<BranchInfo>),
    Saved {
        branch: BranchInfo,
        turns: Vec<Message>,
    },
    Unsaved,
}

#[derive(Serialize, TS)]
pub struct BranchInfo {
    id: String,
    parent: Option<String>,
    count: String,
}

#[derive(Serialize, TS)]
pub struct Message {
    id: String,
    player: String,
    coach: String,
}

impl From<Branch> for BranchInfo {
    fn from(b: Branch) -> Self {
        Self {
            id: b.id.to_string(),
            parent: b.parent.map(|p| p.to_string()),
            count: b.revision.to_string(),
        }
    }
}

impl From<Conversation> for Archive {
    fn from(c: Conversation) -> Self {
        Self::Saved {
            branch: c.branch.into(),
            turns: c
                .turns
                .into_iter()
                .map(|t| Message {
                    id: t.id.to_string(),
                    player: t.exchange.player,
                    coach: t.exchange.coach,
                })
                .collect(),
        }
    }
}

fn expected(input: &CoachInput) -> Result<Revisions, ()> {
    Ok(Revisions {
        library: number(&input.library)?,
        board: number(&input.revision)?,
    })
}

pub(super) async fn browse(
    db: &Library,
    input: &CoachInput,
    dialogue: &mut Dialogue,
    archive: &mut Option<Archive>,
) -> Result<CoachOutcome, ()> {
    let revisions = expected(input)?;
    let action = match &input.action {
        CoachAction::History => {
            let list = db.sessions().await.map_err(|_| ())?;
            if list.revisions != revisions {
                return Ok(CoachOutcome::Stale);
            }
            *archive = Some(Archive::List(
                list.branches.into_iter().map(Into::into).collect(),
            ));
            return Ok(CoachOutcome::History);
        }
        CoachAction::Resume(branch) => Action::Resume(id(branch)?),
        CoachAction::Fork(turn) => Action::Fork {
            branch: id(input.branch.as_deref().ok_or(())?)?,
            turn: id(turn)?,
        },
        _ => return Err(()),
    };
    let Some(c) = db.dialogue(revisions, action).await.map_err(|_| ())? else {
        return Ok(CoachOutcome::Stale);
    };
    let branch = c.branch.id;
    let board = c.revisions.board;
    *archive = Some(c.into());
    dialogue.card = None;
    Ok(super::lesson::resume(db, branch, board, dialogue)
        .await
        .unwrap_or_else(super::lesson::failure))
}

// Archive only host-rendered exchanges. Playback and tool activity are transient.
fn exchange(result: &CoachOutcome, english: bool) -> Option<Exchange> {
    let tr = |en: &'static str, ru: &'static str| if english { en } else { ru };
    let (player, coach) = match result {
        CoachOutcome::Opened { white, utc, .. } => (
            tr(
                "Open my last rapid loss",
                "Открой моё последнее поражение в рапиде",
            ),
            format!(
                "{} · {} UTC",
                if *white {
                    tr("You played White", "Вы играли белыми")
                } else {
                    tr("You played Black", "Вы играли чёрными")
                },
                time::OffsetDateTime::from_unix_timestamp(utc.parse().ok()?)
                    .ok()?
                    .date()
            ),
        ),
        CoachOutcome::Card {
            run,
            san,
            compare,
            predict,
            ..
        } => {
            let prompt = match (compare, predict) {
                (Some(c), Some(p)) => format!(
                    "{} {}",
                    if *c {
                        tr("Compare the two positions.", "Сравните две позиции.")
                    } else {
                        tr("Follow the moving piece.", "Проследите за ходом фигуры.")
                    },
                    if *p {
                        tr("What reply do you expect?", "Какого ответа вы ожидаете?")
                    } else {
                        tr("What changed?", "Что изменилось?")
                    }
                ),
                _ => tr("Verified line only", "Только проверенный вариант").into(),
            };
            (
                tr("Show a verified line", "Покажи проверенный вариант"),
                format!(
                    "{} #{run} · {san}. {prompt}",
                    tr("Stockfish line", "Вариант Stockfish")
                ),
            )
        }
        _ => return None,
    };
    Some(Exchange {
        player: player.into(),
        coach,
    })
}

pub(super) async fn save(
    db: &Library,
    input: &CoachInput,
    result: &CoachOutcome,
) -> Option<Archive> {
    let exchange = exchange(result, input.english)?;
    let Ok(mut revisions) = expected(input) else {
        return Some(Archive::Unsaved);
    };
    if let CoachOutcome::Opened { revision, .. } = result {
        revisions.board = number(revision).ok()?;
    }
    let action = match input.branch.as_deref().map(id).transpose() {
        Ok(Some(branch)) => Action::Append { branch, exchange },
        Ok(None) => Action::Start(exchange),
        Err(()) => return Some(Archive::Unsaved),
    };
    Some(match db.dialogue(revisions, action).await {
        Ok(Some(c)) => c.into(),
        _ => Archive::Unsaved,
    })
}
