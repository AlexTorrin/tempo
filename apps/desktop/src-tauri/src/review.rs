use crate::analysis::{EngineResult, EngineScore};
use analysis::{Assessment, Grade, Pass, WhiteSample};
use game_library::NodeRef;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum ReviewPass {
    Quick,
    Deep,
    Refresh { node: String },
}

impl ReviewPass {
    pub fn resolve(&self) -> Result<Pass, EngineResult> {
        Ok(match self {
            Self::Quick => Pass::Quick,
            Self::Deep => Pass::Deep { bookmarks: vec![] },
            Self::Refresh { node } => match NodeRef::parse(node) {
                Some(NodeRef::Source(node)) => Pass::Refresh { node },
                _ => return Err(EngineResult::Failed),
            },
        })
    }
}

#[derive(Serialize, TS)]
pub struct MoveReport {
    classifier: String,
    white: (usize, usize),
    black: (usize, usize),
    plies: Vec<MoveRow>,
}

#[derive(Serialize, TS)]
pub struct MoveRow {
    checkpoint: Option<String>,
    before: String,
    node: String,
    uci: String,
    white: bool,
    decision: Decision,
}

#[derive(Serialize, TS)]
pub enum Decision {
    Pending,
    Unavailable,
    Uncertain,
    Verified {
        grade: Rating,
        loss_bp: u16,
        forced: bool,
        best: String,
        run: String,
        budget: String,
        start: Point,
        end: Option<Point>,
    },
}

#[derive(Serialize, TS)]
pub enum Rating {
    Best,
    Excellent,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

#[derive(Serialize, TS)]
pub struct Point {
    score: EngineScore,
    expectation_bp: Option<u16>,
}

impl From<WhiteSample> for Point {
    fn from(sample: WhiteSample) -> Self {
        Self {
            score: sample.score.into(),
            expectation_bp: sample.expectation_bp,
        }
    }
}

pub fn decision(review: Option<analysis::Review>) -> Decision {
    let Some(review) = review else {
        return Decision::Pending;
    };
    let budget = review.budget().to_string();
    match review.assessment {
        Assessment::Unavailable => Decision::Unavailable,
        Assessment::Uncertain => Decision::Uncertain,
        Assessment::Verified { grade, loss_bp } => Decision::Verified {
            grade: match grade {
                Grade::Best => Rating::Best,
                Grade::Excellent => Rating::Excellent,
                Grade::Good => Rating::Good,
                Grade::Inaccuracy => Rating::Inaccuracy,
                Grade::Mistake => Rating::Mistake,
                Grade::Blunder => Rating::Blunder,
            },
            loss_bp,
            forced: review.forced,
            best: review.root.evidence.iteration.lines[0].moves[0].clone(),
            run: review.root.id.to_string(),
            budget,
            start: review.before.into(),
            end: review.after.map(Into::into),
        },
    }
}

impl From<adapters::Report> for MoveReport {
    fn from(report: adapters::Report) -> Self {
        Self {
            classifier: analysis::CLASSIFIER.into(),
            white: (report.white.verified, report.white.total),
            black: (report.black.verified, report.black.total),
            plies: report
                .plies
                .into_iter()
                .map(|ply| MoveRow {
                    checkpoint: ply.checkpoint.map(|id| id.to_string()),
                    before: NodeRef::Source(ply.before).key(),
                    node: NodeRef::Source(ply.after).key(),
                    uci: ply.uci,
                    white: ply.white,
                    decision: decision(ply.review),
                })
                .collect(),
        }
    }
}
