//! Review legal plies using verified, comparable Stockfish runs.
#![forbid(unsafe_code)]

use engine::{CancellationToken, Error, Priority, Queue, Request, Run, Score, Variation, Wdl};

mod explanation;
pub use explanation::{Explanation, MoveFacts, Witness, explain, explain_replay};

#[cfg(test)]
mod tests;

pub const CLASSIFIER: &str = "tempo-wdl-v1";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub verified: usize,
    pub total: usize,
}

impl Coverage {
    pub fn count(&mut self, review: Option<&Review>) {
        self.total += 1;
        if let Some(Assessment::Verified { .. }) = review.map(|r| &r.assessment) {
            self.verified += 1;
        }
    }
}

pub enum Pass {
    Quick,
    Deep { bookmarks: Vec<i64> },
    Refresh { node: i64 },
}

impl Pass {
    pub fn selects(&self, node: i64, previous: Option<&Review>, budget: u64) -> bool {
        let deeper = previous.is_none_or(|r| r.budget() < budget);
        match self {
            Self::Quick => deeper,
            Self::Refresh { node: target } => *target == node,
            Self::Deep { bookmarks } => {
                deeper
                    && (bookmarks.contains(&node)
                        || matches!(
                            previous.map(|r| &r.assessment),
                            Some(
                                Assessment::Uncertain | Assessment::Verified { loss_bp: 501.., .. }
                            )
                        ))
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Grade {
    Best,
    Excellent,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Assessment {
    Unavailable,
    Uncertain,
    Verified { grade: Grade, loss_bp: u16 },
}

impl Assessment {
    /// Accept sound alternatives without treating insufficient evidence as failure.
    pub fn lesson_accepted(&self) -> Option<bool> {
        match self {
            Self::Verified { grade, .. } => Some(matches!(
                grade,
                Grade::Best | Grade::Excellent | Grade::Good
            )),
            Self::Unavailable | Self::Uncertain => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct WhiteSample {
    pub score: Score,
    pub expectation_bp: Option<u16>,
}

#[derive(Debug)]
pub struct Review {
    budget: u64,
    pub root: Run,
    pub constrained: Option<Run>,
    /// Zero-based index in the constrained run if present, otherwise the root.
    pub played_index: usize,
    pub resulting: Option<Run>,
    pub forced: bool,
    pub assessment: Assessment,
    pub before: WhiteSample,
    pub after: Option<WhiteSample>,
}

impl Review {
    pub fn budget(&self) -> u64 {
        self.budget
    }
}

fn classify(best: Option<Wdl>, played: Option<Wdl>, top: bool) -> Assessment {
    let (Some(best), Some(played)) = (best, played) else {
        return Assessment::Unavailable;
    };
    let best = best.expectation_basis_points();
    let played = played.expectation_basis_points();
    if played > best + 200 {
        return Assessment::Uncertain;
    }
    let loss_bp = best.saturating_sub(played);
    let grade = match loss_bp {
        _ if top => Grade::Best,
        ..=200 => Grade::Excellent,
        201..=500 => Grade::Good,
        501..=1000 => Grade::Inaccuracy,
        1001..=2000 => Grade::Mistake,
        _ => Grade::Blunder,
    };
    Assessment::Verified { grade, loss_bp }
}

fn sample(run: &Run) -> WhiteSample {
    let white = run.evidence.white_to_move;
    let pv = &run.evidence.iteration.lines[0];
    let sign = if white { 1 } else { -1 };
    WhiteSample {
        score: match pv.score {
            Score::Centipawns(cp) => Score::Centipawns(sign * cp),
            Score::Mate(m) => Score::Mate(sign * m),
        },
        expectation_bp: pv.wdl.map(|wdl| {
            let bp = wdl.expectation_basis_points();
            if white { bp } else { 10_000 - bp }
        }),
    }
}

fn find(lines: &[Variation], played: &str) -> Option<usize> {
    lines.iter().position(|pv| pv.moves[0] == played)
}

/// Pass an unrestricted pre-move request. Queue validation guarantees
/// nonempty exact lines, legal continuations and candidate membership.
pub async fn review(
    queue: &Queue,
    priority: Priority,
    request: Request,
    played: &str,
    cancel: &CancellationToken,
) -> Result<Review, Error> {
    if !queue.is_pinned() {
        return Err(Error::Executable);
    }
    compare(request, played, |req| queue.submit(priority, req, cancel)).await
}

pub async fn replay(
    line: chess_core::GameLine,
    nodes: u64,
    played: &str,
    mut runs: engine::Replay,
) -> Result<Review, Error> {
    let request = Request {
        line,
        nodes,
        ..Request::default()
    };
    let result = compare(request, played, |req| {
        std::future::ready(runs.next_run(req))
    })
    .await?;
    if !runs.finished() {
        return Err(Error::Storage);
    }
    Ok(result)
}

async fn compare<F: Future<Output = Result<Run, Error>>>(
    mut request: Request,
    played: &str,
    mut submit: impl FnMut(Request) -> F,
) -> Result<Review, Error> {
    if !request.candidates.is_empty() {
        return Err(Error::Candidates);
    }
    if request.line.is_terminal() {
        return Err(Error::Terminal);
    }
    let forced = request.line.current().legal_moves().len() == 1;
    let mut child = request.line.clone();
    let played = child.play_uci(played).map_err(|_| Error::Candidates)?.uci;
    let budget = request.nodes;
    let root = submit(request.clone()).await?;
    let lines = &root.evidence.iteration.lines;
    let (constrained, played_index) = match find(lines, &played) {
        Some(index) => (None, index),
        None => {
            let mut candidate = request.clone();
            candidate.candidates.push(played);
            (Some(submit(candidate).await?), 0)
        }
    };
    let source = constrained.as_ref().unwrap_or(&root);
    let pv = &source.evidence.iteration.lines[played_index];
    let assessment = classify(
        lines[0].wdl,
        pv.wdl,
        constrained.is_none() && played_index == 0,
    );
    let resulting = if child.is_terminal() {
        None
    } else {
        request.line = child;
        Some(submit(request).await?)
    };
    Ok(Review {
        budget,
        before: sample(&root),
        after: resulting.as_ref().map(sample),
        root,
        constrained,
        played_index,
        resulting,
        forced,
        assessment,
    })
}
