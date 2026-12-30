use crate::{Review, replay, review};
use chess_core::{GameLine, MoveNotation, PositionSnapshot};
use chess_knowledge::{Comparison, compare};
use engine::{CancellationToken, Error, Priority, Queue, Replay, Request, Run};

#[derive(Debug)]
pub struct Explanation {
    /// Assessment and scores from the very same comparison as the facts.
    pub review: Review,
    pub played: MoveFacts,
    /// Absent when the played move is already the first root choice.
    pub alternative: Option<MoveFacts>,
}

#[derive(Debug)]
pub struct MoveFacts {
    pub board: Comparison,
    pub run_id: i64,
    pub pv_index: usize,
    /// A one-ply PV supplies no searched reply.
    pub witness: Option<Witness>,
}

#[derive(Debug)]
pub struct Witness {
    pub line: Vec<MoveNotation>,
    /// Only at the PV endpoint, relative to the pre-move balance.
    /// Neither a forced outcome nor attribution to any particular motif.
    pub mover_material_delta: i32,
}

fn balance(position: &PositionSnapshot, white: bool) -> i32 {
    position
        .placements()
        .into_iter()
        .map(|p| {
            let value = match p.piece.to_ascii_lowercase() {
                'p' => 1,
                'n' | 'b' => 3,
                'r' => 5,
                'q' => 9,
                _ => 0,
            };
            if p.piece.is_ascii_uppercase() == white {
                value
            } else {
                -value
            }
        })
        .sum()
}

fn witness(root: &GameLine, moves: &[String]) -> Result<Option<Witness>, Error> {
    if moves.len() < 2 {
        return Ok(None);
    }
    let white = root.current().white_to_move();
    let mut path = root.clone();
    let mut line = Vec::with_capacity(moves.len());
    for uci in moves {
        if path.is_terminal() {
            return Err(Error::Incomplete);
        }
        line.push(path.play_uci(uci).map_err(|_| Error::Incomplete)?);
    }
    Ok(Some(Witness {
        line,
        mover_material_delta: balance(path.current(), white) - balance(root.current(), white),
    }))
}

fn facts(node_id: u64, root: &GameLine, run: &Run, pv_index: usize) -> Result<MoveFacts, Error> {
    let moves = &run.evidence.iteration.lines[pv_index].moves;
    Ok(MoveFacts {
        board: compare(node_id, root, &moves[0]).map_err(|_| Error::Incomplete)?,
        run_id: run.id,
        pv_index,
        witness: witness(root, moves)?,
    })
}

// Keep this private: only consume a fresh review tied to this exact path.
fn from_review(node_id: u64, root: &GameLine, result: Review) -> Result<Explanation, Error> {
    let source = result.constrained.as_ref().unwrap_or(&result.root);
    let played = facts(node_id, root, source, result.played_index)?;
    let alternative = (result.constrained.is_some() || result.played_index != 0)
        .then(|| facts(node_id, root, &result.root, 0))
        .transpose()?;
    Ok(Explanation {
        review: result,
        played,
        alternative,
    })
}

pub async fn explain(
    node_id: u64,
    queue: &Queue,
    priority: Priority,
    request: Request,
    played: &str,
    cancel: &CancellationToken,
) -> Result<Explanation, Error> {
    let root = request.line.clone();
    let result = review(queue, priority, request, played, cancel).await?;
    from_review(node_id, &root, result)
}

pub async fn explain_replay(
    node_id: u64,
    root: &GameLine,
    nodes: u64,
    played: &str,
    runs: Replay,
) -> Result<Explanation, Error> {
    let result = replay(root.clone(), nodes, played, runs).await?;
    from_review(node_id, root, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_gain_requires_reply_and_counts_recapture() {
        let root =
            GameLine::new(PositionSnapshot::from_fen("7k/8/8/8/8/8/r7/QK6 b - - 0 1").unwrap());
        let mut moves = vec!["a2a1".into()];
        assert!(witness(&root, &moves).unwrap().is_none());
        moves.push("b1a1".into());
        assert_eq!(
            witness(&root, &moves)
                .unwrap()
                .unwrap()
                .mover_material_delta,
            4
        );
        moves[1] = "b1b2".into();
        assert_eq!(
            witness(&root, &moves)
                .unwrap()
                .unwrap()
                .mover_material_delta,
            9
        );
        moves[1] = "b1c1".into();
        assert_eq!(witness(&root, &moves).unwrap_err(), Error::Incomplete);
    }
}
