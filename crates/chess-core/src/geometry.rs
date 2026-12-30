use super::{GameLine, PositionSnapshot};
use shakmaty::{Position, Square};

/// Algebraic coordinates and case-sensitive FEN piece symbol.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Placement {
    pub square: String,
    pub piece: char,
    /// Includes friendly blockers and attacks by pinned pieces.
    pub attacks: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Capture {
    pub uci: String,
    pub victim_square: String,
}

impl PositionSnapshot {
    pub fn placements(&self) -> Vec<Placement> {
        let board = self.position.board();
        board
            .occupied()
            .into_iter()
            .map(|square| Placement {
                square: square.to_string(),
                piece: board.piece_at(square).expect("occupied square").char(),
                attacks: board
                    .attacks_from(square)
                    .into_iter()
                    .map(|s| s.to_string())
                    .collect(),
            })
            .collect()
    }
}

impl GameLine {
    /// Number of playable UCI choices and the capture subset for the actual turn.
    pub fn mobility_and_captures(&self) -> (usize, Vec<Capture>) {
        if self.is_terminal() {
            return (0, Vec::new());
        }
        let moves = self.current().position.legal_moves();
        let count = moves.len();
        let captures = moves
            .into_iter()
            .filter(|m| m.is_capture())
            .map(|m| {
                let victim = if m.is_en_passant() {
                    Square::from_coords(m.to().file(), m.from().expect("en passant origin").rank())
                } else {
                    m.to()
                };
                Capture {
                    uci: m.to_uci(shakmaty::CastlingMode::Standard).to_string(),
                    victim_square: victim.to_string(),
                }
            })
            .collect();
        (count, captures)
    }
}
