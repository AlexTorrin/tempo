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
            WorkspaceAction::Select { node } => {
                BoardAction::Select(NodeRef::parse(node).ok_or(())?)
            }
            WorkspaceAction::Play { uci } => {
                if uci.len() > 16 {
                    return Err(());
                }
                BoardAction::Play(uci.clone())
            }
            WorkspaceAction::Back => BoardAction::Back,
            WorkspaceAction::Forward => BoardAction::Forward,
            WorkspaceAction::First => BoardAction::First,
            WorkspaceAction::Flip => BoardAction::Flip,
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
    children: Vec<WorkspaceStep>,
    comments: String,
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
        view: state.view.map(|v| WorkspaceView {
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
            children: v.children.into_iter().map(step).collect(),
            comments: v.comments,
        }),
    }
}

#[cfg(test)]
mod tests {
    use crate::library::{LibraryRequest, handle};
    use serde_json::json;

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
