use super::{Language, Services, Stage, Turn};
use plugins::{Error, LineId, Overlay};
use serde::Deserialize;
use serde_json::json;

/// Localized by the presenter. There is no model-supplied display string.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Idea {
    ComparePositions,
    TracePiece,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Question {
    WhatChanged,
    PredictReply,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Plan {
    pub observation_id: u64,
    pub line_id: LineId,
    pub idea: Idea,
    pub question: Question,
}

fn validate(text: &str, observation: u64, line: LineId) -> Option<Plan> {
    if !text.starts_with('{') {
        return None;
    }
    let plan: Plan = serde_json::from_str(text).ok()?;
    (plan.observation_id == observation && plan.line_id == line).then_some(plan)
}

pub(super) async fn select(
    turn: &mut Turn<'_>,
    services: &impl Services,
    overlay: &Overlay,
    language: Language,
) -> Result<Option<Plan>, Error> {
    for repair in [false, true] {
        let context = json!({
            "language": match language { Language::English => "en", Language::Russian => "ru" },
            "instruction":"Choose a teaching prompt for the verified move. Return the plan as JSON text with exactly the example fields. Copy both IDs. Choose idea comparePositions or tracePiece and question whatChanged or predictReply.",
            "repair":repair,
            "position":overlay.root.fen,
            "move":overlay.arrow.san,
            "example":{"observationId":overlay.overlay_id,"lineId":overlay.line_id,"idea":"tracePiece","question":"whatChanged"}
        }).to_string();
        turn.begin(Stage::Model { repair })?;
        let Some(reply) = services.explain(&context, turn.stop).await else {
            break;
        };
        let cancelled = reply.diagnostics.outcome == Err(llm::Error::Cancelled);
        let failed = reply.diagnostics.outcome.is_err();
        turn.emit(Stage::Usage(reply.diagnostics));
        if cancelled {
            return Err(Error::Cancelled);
        }
        if failed {
            break;
        }
        turn.emit(Stage::Validate);
        if let Some(plan) = reply
            .draft
            .and_then(|d| validate(d.as_str(), overlay.overlay_id, overlay.line_id))
        {
            return Ok(Some(plan));
        }
    }
    turn.emit(Stage::Fallback);
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bound_choices_can_reach_the_presenter() {
        let line = LineId { run_id: 3, pv: 1 };
        let valid = json!({"observationId":2,"lineId":line,"idea":"comparePositions","question":"predictReply"});
        assert!(validate(&valid.to_string(), 2, line).is_some());
        assert!(validate(&valid.to_string(), 3, line).is_none());
        for field in ["idea", "question", "score", "side", "tool", "move"] {
            let mut forged = valid.clone();
            forged[field] = json!("Black +8 O-O");
            assert!(validate(&forged.to_string(), 2, line).is_none());
        }
    }
}
