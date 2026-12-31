use crate::{BoardPosition, ExportNode, MAX_DEPTH, MAX_NODES, export_pgn};
use chess_core::{MAX_LINE_PLIES, MoveNotation, PositionSnapshot};

/// Session-local indices are never source or hypothesis database IDs.
#[derive(Clone, Debug)]
pub enum TemporaryAction {
    Play(String),
    Select(usize),
    Back,
    Forward,
    First,
    Flip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporaryError {
    Conflict,
    Illegal,
    Missing,
    Limit,
    Empty,
}

#[derive(Debug)]
pub struct TemporaryStep {
    pub node: usize,
    pub san: Option<String>,
    pub ply: usize,
}

/// Legal position facts only. No library identity, score or recommendation.
#[derive(Debug)]
pub struct TemporaryView {
    pub revision: i64,
    pub node: usize,
    pub black: bool,
    pub position: BoardPosition,
    pub path: Vec<TemporaryStep>,
    pub variations: Option<Vec<(usize, TemporaryStep, String)>>,
    pub children: Vec<TemporaryStep>,
}

#[derive(Clone)]
struct Node {
    parent: Option<usize>,
    children: Vec<usize>,
    position: PositionSnapshot,
    played: Option<MoveNotation>,
    ply: usize,
    variation_depth: usize,
}

/// The desktop host owns one instance per workspace session. Dropping it
/// discards every unsaved move; this type has no persistence or transport.
#[derive(Clone)]
pub struct TemporaryBoard {
    nodes: Vec<Node>,
    current: usize,
    black: bool,
    revision: i64,
}

impl Default for TemporaryBoard {
    fn default() -> Self {
        Self {
            nodes: vec![Node {
                parent: None,
                children: vec![],
                position: PositionSnapshot::default(),
                played: None,
                ply: 0,
                variation_depth: 0,
            }],
            current: 0,
            black: false,
            revision: 0,
        }
    }
}

impl TemporaryBoard {
    pub fn revision(&self) -> i64 {
        self.revision
    }

    fn step(&self, node: usize) -> TemporaryStep {
        let value = &self.nodes[node];
        TemporaryStep {
            node,
            san: value.played.as_ref().map(|m| m.san.clone()),
            ply: value.ply,
        }
    }

    pub fn view(&self) -> TemporaryView {
        let mut path = vec![];
        let mut ancestor = Some(self.current);
        while let Some(node) = ancestor {
            path.push(self.step(node));
            ancestor = self.nodes[node].parent;
        }
        path.reverse();
        let current = &self.nodes[self.current];
        TemporaryView {
            revision: self.revision,
            node: self.current,
            black: self.black,
            position: BoardPosition {
                fen: current.position.fen(),
                white: current.position.white_to_move(),
                legal: current.position.legal_moves(),
            },
            path,
            variations: (self.nodes.len() <= 2049).then(|| {
                self.nodes
                    .iter()
                    .enumerate()
                    .skip(1)
                    .filter_map(|(id, node)| {
                        Some((
                            node.parent?,
                            self.step(id),
                            node.played.as_ref()?.uci.clone(),
                        ))
                    })
                    .collect()
            }),
            children: current.children.iter().map(|&id| self.step(id)).collect(),
        }
    }

    /// Failed or obsolete input leaves the entire tree and revision untouched.
    pub fn apply(
        &mut self,
        expected: i64,
        action: TemporaryAction,
    ) -> Result<TemporaryView, TemporaryError> {
        self.check(expected)?;
        let next = self.revision.checked_add(1).ok_or(TemporaryError::Limit)?;
        self.current = match action {
            TemporaryAction::Play(uci) => self.play(&uci)?,
            TemporaryAction::Select(id) => {
                self.nodes.get(id).ok_or(TemporaryError::Missing)?;
                id
            }
            TemporaryAction::Back => self.nodes[self.current].parent.unwrap_or(self.current),
            TemporaryAction::Forward => self.nodes[self.current]
                .children
                .first()
                .copied()
                .unwrap_or(self.current),
            TemporaryAction::First => 0,
            TemporaryAction::Flip => {
                self.black = !self.black;
                self.current
            }
        };
        self.revision = next;
        Ok(self.view())
    }

    fn check(&self, expected: i64) -> Result<(), TemporaryError> {
        if expected != self.revision {
            return Err(TemporaryError::Conflict);
        }
        Ok(())
    }

    fn play(&mut self, uci: &str) -> Result<usize, TemporaryError> {
        let current = &self.nodes[self.current];
        let (position, played) = current
            .position
            .play_uci(uci)
            .map_err(|_| TemporaryError::Illegal)?;
        if let Some(&id) = current.children.iter().find(|&&id| {
            self.nodes[id]
                .played
                .as_ref()
                .is_some_and(|m| m.uci == played.uci)
        }) {
            return Ok(id);
        }
        let variation_depth = current.variation_depth + usize::from(!current.children.is_empty());
        if current.ply >= MAX_LINE_PLIES
            || self.nodes.len() >= MAX_NODES
            || variation_depth > MAX_DEPTH
        {
            return Err(TemporaryError::Limit);
        }
        let id = self.nodes.len();
        let node = Node {
            parent: Some(self.current),
            children: vec![],
            position,
            played: Some(played),
            ply: current.ply + 1,
            variation_depth,
        };
        self.nodes.push(node);
        self.nodes[self.current].children.push(id);
        Ok(id)
    }

    /// Save all retained branches, not just the selected path. Reuse the
    /// replay-verified exporter, including its import byte/depth budgets.
    pub fn pgn(&self, expected: i64) -> Result<String, TemporaryError> {
        self.check(expected)?;
        if self.nodes.len() == 1 {
            return Err(TemporaryError::Empty);
        }
        let nodes: Vec<_> = self
            .nodes
            .iter()
            .map(|node| ExportNode {
                parent: node.parent,
                san: node.played.as_ref().map(|m| m.san.clone()),
                comments: vec![],
                nags: vec![],
                trial: node.parent.is_some(),
            })
            .collect();
        export_pgn(
            Default::default(),
            &self.nodes[0].position.fen(),
            "*",
            &nodes,
            false,
        )
        .ok_or(TemporaryError::Limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ply_node_and_revision_limits_are_atomic() {
        let mut board = TemporaryBoard::default();
        board.nodes[0].ply = MAX_LINE_PLIES;
        assert_eq!(
            board
                .apply(0, TemporaryAction::Play("e2e4".into()))
                .unwrap_err(),
            TemporaryError::Limit
        );
        assert_eq!(board.nodes.len(), 1);
        board.nodes[0].ply = 0;
        board.revision = i64::MAX;
        assert_eq!(
            board.apply(i64::MAX, TemporaryAction::Flip).unwrap_err(),
            TemporaryError::Limit
        );
        assert!(!board.black);
        board.revision = 0;
        for _ in 1..MAX_NODES {
            board.nodes.push(Node {
                parent: Some(0),
                children: vec![],
                position: PositionSnapshot::default(),
                played: None,
                ply: 1,
                variation_depth: 0,
            });
        }
        assert_eq!(
            board
                .apply(0, TemporaryAction::Play("e2e4".into()))
                .unwrap_err(),
            TemporaryError::Limit
        );
        assert_eq!(board.nodes.len(), MAX_NODES);
        assert_eq!(board.current, 0);
        assert_eq!(board.revision, 0);
    }
}
