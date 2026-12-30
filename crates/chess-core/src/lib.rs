//! Standard-chess legality facade. No persistence, transport or engine evidence.
//!
//! ```
//! use chess_core::GameLine;
//! let mut line = GameLine::default();
//! assert_eq!(line.play_san("e4")?.uci, "e2e4");
//! assert!(line.play_san("e5").is_ok());
//! assert!(line.play_san("e5").is_err());
//! line.undo()?;
//! assert_eq!(line.moves().len(), 1);
//! # Ok::<(), chess_core::ChessError>(())
//! ```

use std::{error::Error, fmt};

mod geometry;
pub use geometry::{Capture, Placement};

use shakmaty::{
    CastlingMode, Chess, EnPassantMode, Move, Position, fen::Fen, san::SanPlus, uci::UciMove,
};

/// Resource limits for untrusted position and manual-move input.
pub const MAX_FEN_BYTES: usize = 512;
pub const MAX_MOVE_BYTES: usize = 16;
pub const MAX_LINE_PLIES: usize = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChessError {
    InputTooLong,
    InvalidFen,
    InvalidNotation,
    IllegalMove,
    IncorrectCheckSuffix,
    HistoryLimit,
    NoPreviousPosition,
}

impl fmt::Display for ChessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InputTooLong => "Chess input exceeds its byte limit",
            Self::InvalidFen => "Invalid standard-chess FEN",
            Self::InvalidNotation => "Invalid move notation",
            Self::IllegalMove => "Move is illegal in this position",
            Self::IncorrectCheckSuffix => "Check suffix disagrees with the legal move",
            Self::HistoryLimit => "Move history exceeds its ply limit",
            Self::NoPreviousPosition => "No previous position",
        })
    }
}

impl Error for ChessError {}

/// Canonical notation for a verified legal move, not a recommendation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MoveNotation {
    pub uci: String,
    pub san: String,
}

/// An immutable legal standard-chess position, including FEN move counters.
///
/// Canonical FEN is not the original import text. Import owners must retain the
/// raw source separately. No evaluation, grade or material-gain claim is made.
#[derive(Clone, Debug, Default)]
pub struct PositionSnapshot {
    position: Chess,
}

impl PositionSnapshot {
    pub fn from_fen(input: &str) -> Result<Self, ChessError> {
        bounded(input, MAX_FEN_BYTES)?;
        if input.split_whitespace().count() != 6 {
            return Err(ChessError::InvalidFen);
        }
        let fen: Fen = input.parse().map_err(|_| ChessError::InvalidFen)?;
        let position = fen
            .into_position(CastlingMode::Standard)
            .map_err(|_| ChessError::InvalidFen)?;
        Ok(Self { position })
    }

    pub fn fen(&self) -> String {
        Fen::from_position(&self.position, EnPassantMode::Always).to_string()
    }

    /// Ordered by UCI for deterministic manual-entry and test behavior.
    pub fn legal_moves(&self) -> Vec<MoveNotation> {
        let mut moves: Vec<_> = self
            .position
            .legal_moves()
            .into_iter()
            .map(|m| self.notation(m))
            .collect();
        moves.sort_unstable_by(|a, b| a.uci.cmp(&b.uci));
        moves
    }

    pub fn is_checkmate(&self) -> bool {
        self.position.is_checkmate()
    }

    pub fn is_stalemate(&self) -> bool {
        self.position.is_stalemate()
    }

    pub fn white_to_move(&self) -> bool {
        self.position.turn().is_white()
    }

    pub fn play_san(&self, input: &str) -> Result<(Self, MoveNotation), ChessError> {
        bounded(input, MAX_MOVE_BYTES)?;
        let san: SanPlus = input.parse().map_err(|_| ChessError::InvalidNotation)?;
        let m = san
            .san
            .to_move(&self.position)
            .map_err(|_| ChessError::IllegalMove)?;
        let canonical = SanPlus::from_move(self.position.clone(), m);
        // Missing check markers are accepted for manual entry, false ones are not.
        if san.suffix.is_some() && san.suffix != canonical.suffix {
            return Err(ChessError::IncorrectCheckSuffix);
        }
        self.play(m)
    }

    pub fn play_uci(&self, input: &str) -> Result<(Self, MoveNotation), ChessError> {
        bounded(input, MAX_MOVE_BYTES)?;
        let uci: UciMove = input.parse().map_err(|_| ChessError::InvalidNotation)?;
        let m = uci
            .to_move(&self.position)
            .map_err(|_| ChessError::IllegalMove)?;
        self.play(m)
    }

    fn notation(&self, m: Move) -> MoveNotation {
        MoveNotation {
            uci: UciMove::from_move(m, CastlingMode::Standard).to_string(),
            san: SanPlus::from_move(self.position.clone(), m).to_string(),
        }
    }

    fn play(&self, m: Move) -> Result<(Self, MoveNotation), ChessError> {
        let position = self
            .position
            .clone()
            .play(m)
            .map_err(|_| ChessError::IllegalMove)?;
        Ok((Self { position }, self.notation(m)))
    }
}

fn bounded(input: &str, limit: usize) -> Result<(), ChessError> {
    if input.len() > limit {
        Err(ChessError::InputTooLong)
    } else {
        Ok(())
    }
}

/// A bounded legal path, not a persisted game or a branched PGN tree.
/// A FEN root carries no invented history. Undo never mutates prior snapshots.
#[derive(Clone, Debug)]
pub struct GameLine {
    root: PositionSnapshot,
    steps: Vec<(PositionSnapshot, MoveNotation)>,
}

impl Default for GameLine {
    fn default() -> Self {
        Self::new(PositionSnapshot::default())
    }
}

impl GameLine {
    pub fn new(root: PositionSnapshot) -> Self {
        Self {
            root,
            steps: Vec::new(),
        }
    }

    pub fn current(&self) -> &PositionSnapshot {
        self.steps.last().map_or(&self.root, |(pos, _)| pos)
    }

    pub fn root(&self) -> &PositionSnapshot {
        &self.root
    }

    /// Automatic endings at this node. Claimable draws remain playable.
    pub fn is_terminal(&self) -> bool {
        let position = &self.current().position;
        position.is_game_over() || position.halfmoves() >= 150 || self.repetition_occurrences() >= 5
    }

    pub fn moves(&self) -> Vec<&MoveNotation> {
        self.steps.iter().map(|(_, notation)| notation).collect()
    }

    pub fn play_san(&mut self, input: &str) -> Result<MoveNotation, ChessError> {
        self.append(self.current().play_san(input))
    }

    pub fn play_uci(&mut self, input: &str) -> Result<MoveNotation, ChessError> {
        self.append(self.current().play_uci(input))
    }

    pub fn undo(&mut self) -> Result<MoveNotation, ChessError> {
        self.steps
            .pop()
            .map(|(_, notation)| notation)
            .ok_or(ChessError::NoPreviousPosition)
    }

    /// Occurrences along this path using legal en passant and castling rights,
    /// excluding counters. This is not an automatic draw or an engine score.
    pub fn repetition_occurrences(&self) -> usize {
        let current = &self.current().position;
        std::iter::once(&self.root)
            .chain(self.steps.iter().map(|(pos, _)| pos))
            .filter(|pos| pos.position == *current)
            .count()
    }

    fn append(
        &mut self,
        played: Result<(PositionSnapshot, MoveNotation), ChessError>,
    ) -> Result<MoveNotation, ChessError> {
        if self.steps.len() >= MAX_LINE_PLIES {
            return Err(ChessError::HistoryLimit);
        }
        let (position, notation) = played?;
        self.steps.push((position, notation.clone()));
        Ok(notation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_limit_is_atomic() {
        let mut line = GameLine::default();
        for ply in 0..MAX_LINE_PLIES {
            line.play_san(["Nf3", "Nf6", "Ng1", "Ng8"][ply % 4])
                .unwrap();
        }
        let before = line.current().fen();
        assert_eq!(line.play_san("Nf3"), Err(ChessError::HistoryLimit));
        assert_eq!(line.current().fen(), before);
        assert_eq!(line.moves().len(), MAX_LINE_PLIES);
    }
}
