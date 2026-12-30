//! Deterministic board observations. No search, evaluation or gain inference.
use chess_core::{ChessError, GameLine, MoveNotation, PositionSnapshot};
use std::collections::{BTreeMap, BTreeSet};

mod motifs;
pub use motifs::{Man, Motif};
mod structure;
pub use structure::Structure;

pub const EXTRACTOR_VERSION: &str = "board-v3";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Side {
    White,
    Black,
}

impl Side {
    fn of(piece: char) -> Self {
        if piece.is_ascii_uppercase() {
            Self::White
        } else {
            Self::Black
        }
    }
}

/// Piece symbols use FEN case. A relation belongs to the source piece's side.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Key {
    Candidate {
        kind: Motif,
        source: Man,
        targets: Vec<Man>,
    },
    Occupies {
        piece: char,
        square: String,
    },
    Material(char),
    Attacks {
        piece: char,
        from: String,
        to: String,
    },
    Defends {
        piece: char,
        from: String,
        target: char,
        to: String,
    },
    LegalCapture {
        piece: char,
        uci: String,
        victim: char,
        square: String,
    },
    Mobility(Side),
    Structure {
        side: Side,
        feature: Structure,
    },
}

impl Key {
    pub fn affected_side(&self) -> Side {
        match *self {
            Self::Candidate { ref source, .. } => Side::of(source.piece),
            Self::Mobility(side) | Self::Structure { side, .. } => side,
            Self::Material(piece)
            | Self::Occupies { piece, .. }
            | Self::Attacks { piece, .. }
            | Self::Defends { piece, .. }
            | Self::LegalCapture { piece, .. } => Side::of(piece),
        }
    }

    pub fn confidence(&self) -> Confidence {
        match self {
            Self::Candidate {
                kind: Motif::Outpost,
                ..
            } => Confidence::Strategic,
            Self::Candidate { .. } => Confidence::Candidate,
            Self::LegalCapture { .. } | Self::Mobility(_) => Confidence::Legal,
            Self::Structure {
                feature: Structure::Backward(_) | Structure::WeakSquare(_) | Structure::Space(_),
                ..
            } => Confidence::Strategic,
            _ => Confidence::Geometric,
        }
    }
}

/// Counts for material, mobility, pawn islands and center attackers;
/// 1 for present relations.
/// Mobility and legal captures are observed only for the side to move.
#[derive(Debug)]
pub struct Features {
    pub position: PositionSnapshot,
    pub values: BTreeMap<Key, usize>,
}

fn features(line: &GameLine) -> Features {
    let position = line.current().clone();
    let placements = position.placements();
    let pieces: BTreeMap<_, _> = placements
        .iter()
        .map(|p| (p.square.as_str(), p.piece))
        .collect();
    let mut values = BTreeMap::new();
    for p in &placements {
        let piece = p.piece;
        values.insert(
            Key::Occupies {
                piece,
                square: p.square.clone(),
            },
            1,
        );
        *values.entry(Key::Material(piece)).or_default() += 1;
        for to in &p.attacks {
            values.insert(
                Key::Attacks {
                    piece,
                    from: p.square.clone(),
                    to: to.clone(),
                },
                1,
            );
            if let Some(&target) = pieces.get(to.as_str())
                && Side::of(piece) == Side::of(target)
            {
                values.insert(
                    Key::Defends {
                        piece,
                        from: p.square.clone(),
                        target,
                        to: to.clone(),
                    },
                    1,
                );
            }
        }
    }
    structure::extend(&placements, &mut values);
    motifs::extend(&placements, &mut values);
    let (mobility, captures) = line.mobility_and_captures();
    let turn = if position.white_to_move() {
        Side::White
    } else {
        Side::Black
    };
    values.insert(Key::Mobility(turn), mobility);
    for capture in captures {
        values.insert(
            Key::LegalCapture {
                piece: pieces[&capture.uci[..2]],
                victim: pieces[capture.victim_square.as_str()],
                square: capture.victim_square,
                uci: capture.uci,
            },
            1,
        );
    }
    Features { position, values }
}

/// Composite identity within a caller-scoped source tree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactId {
    pub extractor_version: &'static str,
    pub node_id: u64,
    pub move_uci: String,
    pub key: Key,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Confidence {
    Candidate,
    Geometric,
    Legal,
    Strategic,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Change {
    pub id: FactId,
    pub before: Option<usize>,
    pub after: Option<usize>,
    pub confidence: Confidence,
}

#[derive(Debug)]
pub struct Comparison {
    pub played: MoveNotation,
    pub before: Features,
    pub after: Features,
    pub changes: Vec<Change>,
}

/// Replay from the supplied pre-move node, preserving repetition history.
pub fn compare(node_id: u64, root: &GameLine, uci: &str) -> Result<Comparison, ChessError> {
    if root.is_terminal() {
        return Err(ChessError::IllegalMove);
    }
    let mut line = root.clone();
    let played = line.play_uci(uci)?;
    let before = features(root);
    let after = features(&line);
    let keys: BTreeSet<_> = before.values.keys().chain(after.values.keys()).collect();
    let mut changes = Vec::new();
    for key in keys {
        let old = before.values.get(key).copied();
        let new = after.values.get(key).copied();
        if old != new {
            changes.push(Change {
                id: FactId {
                    extractor_version: EXTRACTOR_VERSION,
                    node_id,
                    move_uci: played.uci.clone(),
                    key: key.clone(),
                },
                before: old,
                after: new,
                confidence: key.confidence(),
            });
        }
    }
    changes.sort_by_key(|change| match &change.id.key {
        Key::Material(_) => 0,
        Key::Candidate { .. } if change.after.is_some() => 1,
        Key::Occupies { .. } => 2,
        Key::Candidate { .. } | Key::LegalCapture { .. } => 3,
        Key::Structure { .. } => 4,
        _ => 5,
    });
    Ok(Comparison {
        played,
        before,
        after,
        changes,
    })
}

impl Comparison {
    pub fn highlights(&self) -> &[Change] {
        &self.changes[..self.changes.len().min(3)]
    }
}
