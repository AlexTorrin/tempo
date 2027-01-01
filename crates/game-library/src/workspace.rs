use chess_core::{MAX_LINE_PLIES, MoveNotation, PositionSnapshot};

/// Imported occurrences and user hypotheses never share storage IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRef {
    Source(i64),
    Hypothesis(i64),
}

impl NodeRef {
    pub fn parse(value: &str) -> Option<Self> {
        if value.len() > 21 {
            return None;
        }
        let (kind, id) = value.split_once(':')?;
        if id.len() > 19 || !id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let id = id.parse::<i64>().ok().filter(|id| *id > 0)?;
        match kind {
            "s" => Some(Self::Source(id)),
            "h" => Some(Self::Hypothesis(id)),
            _ => None,
        }
    }

    pub fn key(self) -> String {
        match self {
            Self::Source(id) => format!("s:{id}"),
            Self::Hypothesis(id) => format!("h:{id}"),
        }
    }
}

#[derive(Debug)]
pub enum BoardAction {
    Default,
    SelectTemporary(usize),
    Open { game: i64, record: Option<i64> },
    Select(NodeRef),
    Back,
    Forward,
    First,
    Flip,
    Play(String),
    PlayLine(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardNotice {
    Ready,
    Conflict,
    Illegal,
    Missing,
    Limit,
}

#[derive(Debug)]
pub struct BoardPosition {
    pub fen: String,
    pub white: bool,
    pub legal: Vec<MoveNotation>,
}

impl BoardPosition {
    pub fn read(fen: &str) -> Option<Self> {
        let position = PositionSnapshot::from_fen(fen).ok()?;
        Some(Self::of(&position))
    }

    fn of(position: &PositionSnapshot) -> Self {
        let fen = position.fen();
        let white = fen.split_whitespace().nth(1) == Some("w");
        Self {
            fen,
            white,
            legal: position.legal_moves(),
        }
    }
}

pub struct Hypothesis {
    pub position: BoardPosition,
    pub played: MoveNotation,
    pub ply: usize,
}

impl Hypothesis {
    pub fn play(fen: &str, ply: usize, uci: &str) -> Result<Self, BoardNotice> {
        if ply >= MAX_LINE_PLIES {
            return Err(BoardNotice::Limit);
        }
        let position = PositionSnapshot::from_fen(fen).map_err(|_| BoardNotice::Illegal)?;
        let (after, played) = position.play_uci(uci).map_err(|_| BoardNotice::Illegal)?;
        Ok(Self {
            position: BoardPosition::of(&after),
            played,
            ply: ply + 1,
        })
    }
}

#[derive(Debug)]
pub struct BoardStep {
    pub node: NodeRef,
    pub san: Option<String>,
    pub ply: usize,
}

#[derive(Debug)]
pub struct BoardView {
    pub root_fen: String,
    pub revision: i64,
    pub game: i64,
    pub record: i64,
    pub label: String,
    pub previous_source: Option<i64>,
    pub next_source: Option<i64>,
    pub node: NodeRef,
    pub parent: Option<NodeRef>,
    pub black: bool,
    pub position: BoardPosition,
    pub path: Vec<BoardStep>,
    /// Ordered (parent, move, UCI) edges for compact history. None for large trees.
    pub variations: Option<Vec<(NodeRef, BoardStep, String)>>,
    pub children: Vec<BoardStep>,
    pub comments: String,
}

impl BoardView {
    pub fn replay(&self) -> Option<chess_core::GameLine> {
        let mut line = chess_core::GameLine::new(PositionSnapshot::from_fen(&self.root_fen).ok()?);
        for step in self.path.iter().skip(1) {
            line.play_san(step.san.as_deref()?).ok()?;
        }
        (line.current().fen() == self.position.fen).then_some(line)
    }
}

#[derive(Debug)]
pub struct BoardState {
    pub revision: i64,
    pub notice: BoardNotice,
    pub view: Option<BoardView>,
    pub temporary: Option<crate::TemporaryView>,
}

pub trait WorkspaceStore {
    type Error;
    fn workspace(
        &self,
        change: Option<(i64, BoardAction)>,
    ) -> impl Future<Output = Result<BoardState, Self::Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_ids_and_hypotheses_without_engine_claims() {
        for id in ["s:0", "h:-1", "s:+1", "s:9223372036854775808", "x:1", "s:"] {
            assert_eq!(NodeRef::parse(id), None);
        }
        assert_eq!(NodeRef::parse("h:2"), Some(NodeRef::Hypothesis(2)));
        let root = PositionSnapshot::default().fen();
        assert_eq!(
            Hypothesis::play(&root, 0, "e2e5").err(),
            Some(BoardNotice::Illegal)
        );
        assert_eq!(
            Hypothesis::play(&root, MAX_LINE_PLIES, "e2e4").err(),
            Some(BoardNotice::Limit)
        );
        let moved = Hypothesis::play(&root, 0, "e2e4").unwrap();
        assert_eq!(moved.played.san, "e4");
        assert!(!moved.position.white);
        assert_eq!(BoardPosition::read(&root).unwrap().legal.len(), 20);
    }
}
