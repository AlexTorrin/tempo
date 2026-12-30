use crate::{
    analysis::EngineResult,
    review::{Decision, decision},
};
use chess_knowledge::{Change, Confidence, Key, Motif, Side, Structure};
use game_library::{BoardView, NodeRef};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub struct Comparison {
    node: String,
    checkpoint: String,
    decision: Decision,
    played: CardEvidence,
    alternative: Option<CardEvidence>,
}

#[derive(Serialize, TS)]
pub struct CardEvidence {
    san: String,
    uci: String,
    run: String,
    pv: usize,
    witness: Option<(Vec<String>, i32)>,
    facts: Vec<Observation>,
}

#[derive(Serialize, TS)]
pub struct Observation {
    id: String,
    white: bool,
    basis: Basis,
    feature: Feature,
    notation: String,
    before: Option<usize>,
    after: Option<usize>,
}

#[derive(Serialize, TS)]
pub enum Basis {
    Geometric,
    Legal,
    Candidate,
    Strategic,
}

#[derive(Debug, Serialize, TS)]
pub enum Feature {
    Fork,
    Pin,
    Skewer,
    Overload,
    Hanging,
    Outpost,
    Occupies,
    Material,
    Attacks,
    Defends,
    LegalCapture,
    Mobility,
    OpenFile,
    SemiOpenFile,
    PawnIslands,
    Isolated,
    Doubled,
    Passed,
    Backward,
    WeakSquare,
    KingCover,
    CenterControl,
    Space,
}

fn structure(value: Structure) -> (Feature, String) {
    match value {
        Structure::OpenFile(f) => (Feature::OpenFile, f.to_string()),
        Structure::SemiOpenFile(f) => (Feature::SemiOpenFile, f.to_string()),
        Structure::PawnIslands => (Feature::PawnIslands, String::new()),
        Structure::Isolated(s) => (Feature::Isolated, s),
        Structure::Doubled(s) => (Feature::Doubled, s),
        Structure::Passed(s) => (Feature::Passed, s),
        Structure::Backward(s) => (Feature::Backward, s),
        Structure::WeakSquare(s) => (Feature::WeakSquare, s),
        Structure::KingCover { king, pawn } => (Feature::KingCover, format!("{king} · {pawn}")),
        Structure::CenterControl(s) => (Feature::CenterControl, s),
        Structure::Space(s) => (Feature::Space, s),
    }
}

fn describe(key: Key) -> (Feature, String) {
    match key {
        Key::Candidate {
            kind,
            source,
            targets,
        } => {
            let feature = match kind {
                Motif::Fork => Feature::Fork,
                Motif::Pin => Feature::Pin,
                Motif::Skewer => Feature::Skewer,
                Motif::Overload => Feature::Overload,
                Motif::Hanging => Feature::Hanging,
                Motif::Outpost => Feature::Outpost,
            };
            let notation = std::iter::once(source)
                .chain(targets)
                .map(|man| format!("{}{}", man.piece, man.square))
                .collect::<Vec<_>>()
                .join(" · ");
            (feature, notation)
        }
        Key::Occupies { piece, square } => (Feature::Occupies, format!("{piece}{square}")),
        Key::Material(piece) => (Feature::Material, piece.to_string()),
        Key::Attacks { piece, from, to } => (Feature::Attacks, format!("{piece}{from} → {to}")),
        Key::Defends {
            piece,
            from,
            target,
            to,
        } => (Feature::Defends, format!("{piece}{from} → {target}{to}")),
        Key::LegalCapture {
            piece,
            uci,
            victim,
            square,
        } => (
            Feature::LegalCapture,
            format!("{piece} {uci} × {victim}{square}"),
        ),
        Key::Mobility(_) => (Feature::Mobility, String::new()),
        Key::Structure { feature, .. } => structure(feature),
    }
}

impl From<Change> for Observation {
    fn from(change: Change) -> Self {
        let id = change.id;
        let white = id.key.affected_side() == Side::White;
        let (feature, notation) = describe(id.key);
        let basis = match change.confidence {
            Confidence::Geometric => Basis::Geometric,
            Confidence::Legal => Basis::Legal,
            Confidence::Candidate => Basis::Candidate,
            Confidence::Strategic => Basis::Strategic,
        };
        Self {
            id: format!(
                "{}:s:{}:{}:{white}:{feature:?}:{notation}",
                id.extractor_version, id.node_id, id.move_uci
            ),
            white,
            basis,
            feature,
            notation,
            before: change.before,
            after: change.after,
        }
    }
}

impl From<analysis::MoveFacts> for CardEvidence {
    fn from(m: analysis::MoveFacts) -> Self {
        Self {
            san: m.board.played.san,
            uci: m.board.played.uci,
            run: m.run_id.to_string(),
            pv: m.pv_index + 1,
            witness: m.witness.map(|w| {
                (
                    w.line.into_iter().map(|step| step.san).collect(),
                    w.mover_material_delta,
                )
            }),
            facts: m.board.changes.into_iter().map(Into::into).collect(),
        }
    }
}

pub async fn read(
    db: &adapters::Library,
    view: BoardView,
    node: &str,
    checkpoint: &str,
) -> Result<EngineResult, EngineResult> {
    let Some(NodeRef::Source(after)) = NodeRef::parse(node) else {
        return Err(EngineResult::Failed);
    };
    let id = checkpoint.parse().map_err(|_| EngineResult::Failed)?;
    let result = db
        .position_diff(view.revision, view.record, after, id)
        .await
        .map_err(|error| match error {
            engine::Error::Busy => EngineResult::Stale,
            other => other.into(),
        })?;
    Ok(EngineResult::Comparison(Box::new(Comparison {
        node: node.into(),
        checkpoint: id.to_string(),
        decision: decision(Some(result.review)),
        played: result.played.into(),
        alternative: result.alternative.map(Into::into),
    })))
}
