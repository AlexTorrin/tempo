use game_library::{BoardAction, BoardState, NodeRef};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceInput {
    revision: String,
    action: WorkspaceAction,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum WorkspaceAction {
    Default,
    Open {
        game: String,
        record: Option<String>,
    },
    Select {
        node: String,
    },
    Play {
        uci: String,
    },
    PlayLine {
        moves: Vec<String>,
    },
    Back,
    Forward,
    First,
    Flip,
}

pub(crate) fn number(value: &str) -> Result<i64, ()> {
    if value.len() > 19 || value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    value.parse().map_err(|_| ())
}

pub(crate) fn id(value: &str) -> Result<i64, ()> {
    number(value).and_then(|id| if id > 0 { Ok(id) } else { Err(()) })
}

impl WorkspaceInput {
    pub fn validated(&self) -> Result<(i64, BoardAction), ()> {
        let revision = number(&self.revision)?;
        let action = match &self.action {
            WorkspaceAction::Open { game, record } => BoardAction::Open {
                game: id(game)?,
                record: record.as_deref().map(id).transpose()?,
            },
            WorkspaceAction::Select { node } => match node.strip_prefix("t:") {
                Some(index) => {
                    BoardAction::SelectTemporary(usize::try_from(number(index)?).map_err(|_| ())?)
                }
                None => BoardAction::Select(NodeRef::parse(node).ok_or(())?),
            },
            WorkspaceAction::Play { uci } => {
                if uci.len() > 16 {
                    return Err(());
                }
                BoardAction::Play(uci.clone())
            }
            WorkspaceAction::PlayLine { moves } => {
                if !(1..=256).contains(&moves.len()) || moves.iter().any(|m| m.len() > 16) {
                    return Err(());
                }
                BoardAction::PlayLine(moves.clone())
            }
            WorkspaceAction::Back => BoardAction::Back,
            WorkspaceAction::Forward => BoardAction::Forward,
            WorkspaceAction::First => BoardAction::First,
            WorkspaceAction::Flip => BoardAction::Flip,
            WorkspaceAction::Default => BoardAction::Default,
        };
        Ok((revision, action))
    }
}

#[derive(Serialize, TS)]
pub enum WorkspaceNotice {
    Ready,
    Conflict,
    Illegal,
    Missing,
    Limit,
}

#[derive(Serialize, TS)]
pub struct WorkspaceStep {
    node: String,
    san: Option<String>,
    ply: usize,
    hypothesis: bool,
}

fn step(step: game_library::BoardStep) -> WorkspaceStep {
    WorkspaceStep {
        node: step.node.key(),
        san: step.san,
        ply: step.ply,
        hypothesis: matches!(step.node, NodeRef::Hypothesis(_)),
    }
}

#[derive(Serialize, TS)]
pub struct WorkspaceView {
    effects: Option<MoveEffects>,
    temporary: bool,
    revision: String,
    game: String,
    record: String,
    label: String,
    previous_source: Option<String>,
    next_source: Option<String>,
    node: String,
    parent: Option<String>,
    black: bool,
    fen: String,
    white: bool,
    legal: Vec<String>,
    path: Vec<WorkspaceStep>,
    variations: Option<Vec<(String, WorkspaceStep, String)>>,
    children: Vec<WorkspaceStep>,
    comments: String,
}

#[derive(Serialize, TS, Default)]
pub struct MoveEffects {
    cover_lost: Vec<String>,
    gained: Vec<String>,
    lost: Vec<String>,
    targets: Vec<String>,
    defended: Vec<String>,
    replies: Vec<String>,
}

fn effects(mut line: chess_core::GameLine) -> Option<MoveEffects> {
    use chess_knowledge::{Key, Side};
    use std::collections::BTreeMap;
    let played = line.undo().ok()?;
    let diff = chess_knowledge::compare(0, &line, &played.uci).ok()?;
    let mover = if line.current().white_to_move() {
        Side::White
    } else {
        Side::Black
    };
    let mut control = BTreeMap::<String, i32>::new();
    let mut result = MoveEffects::default();
    let destination = &played.uci[2..4];
    for change in diff.changes {
        let key = change.id.key;
        match &key {
            Key::Structure {
                side,
                feature: chess_knowledge::Structure::KingCover { king, pawn },
            } if *side == mover
                && change.after.is_none()
                && !played.san.starts_with("O-O")
                && !played.san.starts_with('K') =>
            {
                result.cover_lost.push(format!("{king} · {pawn}"));
            }
            Key::Attacks { from, to, .. } if key.affected_side() == mover => {
                *control.entry(to.clone()).or_default() +=
                    if change.after.is_some() { 1 } else { -1 };
                if from == destination && change.after.is_some() {
                    result.targets.push(to.clone());
                }
            }
            Key::Defends { from, to, .. } if from == destination && change.after.is_some() => {
                result.defended.push(to.clone());
            }
            Key::LegalCapture { square, uci, .. }
                if square == destination && change.after.is_some() =>
            {
                result.replies.push(uci.clone());
            }
            _ => {}
        }
    }
    for (square, count) in control {
        if count > 0 {
            result.gained.push(square);
        } else if count < 0 {
            result.lost.push(square);
        }
    }
    Some(result)
}

pub(crate) fn temporary_line(view: &game_library::TemporaryView) -> Option<chess_core::GameLine> {
    let mut line = chess_core::GameLine::default();
    for step in view.path.iter().skip(1) {
        line.play_san(step.san.as_deref()?).ok()?;
    }
    if line.current().fen() != view.position.fen {
        return None;
    }
    Some(line)
}

#[derive(Serialize, TS)]
pub struct WorkspaceReply {
    revision: String,
    notice: WorkspaceNotice,
    view: Option<WorkspaceView>,
}

pub fn reply(state: BoardState) -> WorkspaceReply {
    use game_library::BoardNotice as N;
    let notice = match state.notice {
        N::Ready => WorkspaceNotice::Ready,
        N::Conflict => WorkspaceNotice::Conflict,
        N::Illegal => WorkspaceNotice::Illegal,
        N::Missing => WorkspaceNotice::Missing,
        N::Limit => WorkspaceNotice::Limit,
    };
    WorkspaceReply {
        revision: state.revision.to_string(),
        notice,
        view: state
            .view
            .map(|v| WorkspaceView {
                effects: v.replay().and_then(effects),
                temporary: false,
                revision: v.revision.to_string(),
                game: v.game.to_string(),
                record: v.record.to_string(),
                label: v.label,
                previous_source: v.previous_source.map(|id| id.to_string()),
                next_source: v.next_source.map(|id| id.to_string()),
                node: v.node.key(),
                parent: v.parent.map(NodeRef::key),
                black: v.black,
                fen: v.position.fen,
                white: v.position.white,
                legal: v.position.legal.into_iter().map(|m| m.uci).collect(),
                path: v.path.into_iter().map(step).collect(),
                variations: v.variations.map(|edges| {
                    edges
                        .into_iter()
                        .map(|(parent, child, uci)| (parent.key(), step(child), uci))
                        .collect()
                }),
                children: v.children.into_iter().map(step).collect(),
                comments: v.comments,
            })
            .or_else(|| state.temporary.map(|v| temporary(v, state.revision))),
    }
}

fn temporary(v: game_library::TemporaryView, revision: i64) -> WorkspaceView {
    fn step(v: game_library::TemporaryStep) -> WorkspaceStep {
        WorkspaceStep {
            node: format!("t:{}", v.node),
            san: v.san,
            ply: v.ply,
            hypothesis: v.ply > 0,
        }
    }
    WorkspaceView {
        effects: temporary_line(&v).and_then(effects),
        temporary: true,
        revision: revision.to_string(),
        // Presentation-only values: a temporary board has no database identity.
        game: String::new(),
        record: String::new(),
        label: String::new(),
        previous_source: None,
        next_source: None,
        node: format!("t:{}", v.node),
        parent: v.path.iter().rev().nth(1).map(|p| format!("t:{}", p.node)),
        black: v.black,
        fen: v.position.fen,
        white: v.position.white,
        legal: v.position.legal.into_iter().map(|m| m.uci).collect(),
        path: v.path.into_iter().map(step).collect(),
        variations: v.variations.map(|edges| {
            edges
                .into_iter()
                .map(|(parent, child, uci)| (format!("t:{parent}"), step(child), uci))
                .collect()
        }),
        children: v.children.into_iter().map(step).collect(),
        comments: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use crate::library::{LibraryRequest, handle};
    use serde_json::json;

    #[test]
    fn move_effects_require_a_replayed_move_and_distinguish_legal_replies() {
        let mut line = chess_core::GameLine::default();
        assert!(super::effects(line.clone()).is_none());
        line.play_uci("e2e4").unwrap();
        let e4 = super::effects(line.clone()).unwrap();
        assert!(e4.gained.contains(&"d5".to_string()));
        assert!(!e4.lost.contains(&"d3".to_string()));
        assert!(!e4.cover_lost.is_empty());
        assert!(e4.replies.is_empty());
        line.play_uci("d7d5").unwrap();
        assert!(
            super::effects(line)
                .unwrap()
                .replies
                .contains(&"e4d5".to_string())
        );
    }

    #[tokio::test]
    async fn default_board_ipc_is_legal_session_local_and_saved_only_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let db = adapters::Library::open(dir.path()).await.unwrap();
        let read = || request(serde_json::Value::Null, serde_json::Value::Null);
        let root = serde_json::to_value(handle(&db, read()).await.unwrap()).unwrap();
        assert_eq!(root["board"]["view"]["temporary"], true);
        assert_eq!(root["board"]["view"]["node"], "t:0");
        assert_eq!(root["board"]["view"]["legal"].as_array().unwrap().len(), 20);
        let moved = handle(
            &db,
            request(
                json!({
                    "revision":"0", "action":{"Play":{"uci":"e2e4"}}
                }),
                serde_json::Value::Null,
            ),
        )
        .await
        .unwrap();
        let moved = serde_json::to_value(moved).unwrap();
        assert_eq!(moved["board"]["view"]["node"], "t:1");
        assert_eq!(moved["board"]["view"]["path"][1]["hypothesis"], true);
        assert_eq!(moved["games"], "0");
        assert_eq!(moved["revision"], "0");
        for node in ["t:-1", "t:", "t:9223372036854775808", "t:+1"] {
            assert!(
                handle(
                    &db,
                    request(
                        json!({
                            "revision":"1", "action":{"Select":{"node":node}}
                        }),
                        serde_json::Value::Null
                    )
                )
                .await
                .is_err()
            );
        }
        let mut save = read();
        save.action = Some(crate::library::LibraryAction::SaveTemporary { board: "1".into() });
        let saved = serde_json::to_value(handle(&db, save).await.unwrap()).unwrap();
        assert_eq!(saved["notice"], "TemporarySaved");
        assert_eq!(saved["games"], "1");
        assert_eq!(saved["board"]["view"]["temporary"], true);
        db.close().await;
        let db = adapters::Library::open(dir.path()).await.unwrap();
        let restored = serde_json::to_value(handle(&db, read()).await.unwrap()).unwrap();
        assert_eq!(restored["games"], "1");
        assert_eq!(restored["board"]["view"]["node"], "t:0");
        assert!(
            restored["board"]["view"]["children"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(restored["board"]["view"].get("evaluation").is_none());
    }

    fn request(board: serde_json::Value, source: serde_json::Value) -> LibraryRequest {
        serde_json::from_value(json!({
            "request": "board-test", "session": "local", "revision": "0",
            "source": source, "query": null, "board": board,
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn malformed_board_requests_cannot_mutate_an_import_or_workspace() {
        assert!(serde_json::from_value::<super::WorkspaceInput>(json!({
            "revision": "0", "action": { "Open": { "game": "1", "record": null, "capability": "shell" } }
        })).is_err());
        let dir = tempfile::tempdir().unwrap();
        let db = adapters::Library::open(dir.path()).await.unwrap();
        let import = json!({"kind":"Manual","label":"test","raw":"e4 e5"});
        let open = json!({"revision":"0","action":{"Open":{"game":"1","record":null}}});
        assert!(handle(&db, request(open, import)).await.is_err());
        for board in [
            json!({"revision":"-1","action":"Flip"}),
            json!({"revision":"0","action":{"Select":{"node":"h:-1"}}}),
            json!({"revision":"0","action":{"Open":{"game":"9223372036854775808","record":null}}}),
            json!({"revision":"0","action":{"Play":{"uci":"x".repeat(17)}}}),
        ] {
            assert!(
                handle(&db, request(board, serde_json::Value::Null))
                    .await
                    .is_err()
            );
        }
        assert_eq!(db.summary().await.unwrap().revision, 0);
    }

    #[tokio::test]
    async fn desktop_round_trip_restores_board_and_rejects_stale_events() {
        let dir = tempfile::tempdir().unwrap();
        let db = adapters::Library::open(dir.path()).await.unwrap();
        handle(
            &db,
            request(
                serde_json::Value::Null,
                json!({"kind":"Manual","label":"test","raw":"e4 e5"}),
            ),
        )
        .await
        .unwrap();
        let open = handle(
            &db,
            request(
                json!({"revision":"0","action":{"Open":{"game":"1","record":null}}}),
                serde_json::Value::Null,
            ),
        )
        .await
        .unwrap();
        let wire = serde_json::to_value(open).unwrap();
        assert_eq!(wire["board"]["view"]["legal"].as_array().unwrap().len(), 20);
        assert_eq!(wire["board"]["view"]["revision"], "1");
        assert!(wire["board"]["view"].get("evaluation").is_none());
        let stale = handle(
            &db,
            request(
                json!({"revision":"0","action":"Flip"}),
                serde_json::Value::Null,
            ),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(stale).unwrap()["board"]["notice"],
            "Conflict"
        );
        db.close().await;
        let db = adapters::Library::open(dir.path()).await.unwrap();
        let restored = handle(
            &db,
            request(serde_json::Value::Null, serde_json::Value::Null),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(restored).unwrap()["board"]["view"]["game"],
            "1"
        );
    }
}
