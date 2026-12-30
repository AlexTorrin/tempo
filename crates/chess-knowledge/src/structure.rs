use super::{Key, Side};
use chess_core::Placement;
use std::collections::{BTreeMap, BTreeSet};

/// Coordinates always use the board's absolute algebraic notation.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Structure {
    OpenFile(char),
    SemiOpenFile(char),
    PawnIslands,
    Isolated(String),
    Doubled(String),
    Passed(String),
    Backward(String),
    WeakSquare(String),
    KingCover { king: String, pawn: String },
    CenterControl(String),
    Space(String),
}

fn file(square: &str) -> u8 {
    square.as_bytes()[0]
}

// Compare both armies in the observing side's direction of advance.
fn rank(side: Side, square: &str) -> u8 {
    let r = square.as_bytes()[1] - b'0';
    match side {
        Side::White => r,
        Side::Black => 9 - r,
    }
}

struct Army<'a> {
    side: Side,
    king: &'a str,
    pawns: Vec<&'a str>,
    pawn_attacks: BTreeSet<&'a str>,
    attacks: BTreeMap<&'a str, usize>,
}

impl<'a> Army<'a> {
    fn new(side: Side, board: &'a [Placement]) -> Self {
        let mut king = None;
        let mut pawns = Vec::new();
        let mut pawn_attacks = BTreeSet::new();
        let mut attacks = BTreeMap::new();
        for p in board.iter().filter(|p| Side::of(p.piece) == side) {
            match p.piece.to_ascii_lowercase() {
                'k' => king = Some(p.square.as_str()),
                'p' => {
                    pawns.push(p.square.as_str());
                    pawn_attacks.extend(p.attacks.iter().map(String::as_str));
                }
                _ => {}
            }
            for target in &p.attacks {
                *attacks.entry(target.as_str()).or_default() += 1;
            }
        }
        Self {
            side,
            king: king.expect("validated standard position"),
            pawns,
            pawn_attacks,
            attacks,
        }
    }

    fn has_file(&self, f: u8) -> bool {
        self.pawns.iter().any(|p| file(p) == f)
    }

    fn files(&self, enemy: &Self, facts: &mut BTreeMap<Structure, usize>) {
        let mut islands = 0;
        let mut previous = false;
        for f in b'a'..=b'h' {
            let occupied = self.has_file(f);
            if occupied && !previous {
                islands += 1;
            } else if !occupied {
                let feature = if enemy.has_file(f) {
                    Structure::SemiOpenFile(char::from(f))
                } else {
                    Structure::OpenFile(char::from(f))
                };
                facts.insert(feature, 1);
            }
            previous = occupied;
        }
        facts.insert(Structure::PawnIslands, islands);
    }

    fn pawn_features(
        &self,
        pawn: &str,
        enemy: &Self,
        board: &[Placement],
        facts: &mut BTreeMap<Structure, usize>,
    ) {
        let f = file(pawn);
        let r = rank(self.side, pawn);
        let distance = |p: &str| file(p).abs_diff(f);
        if self.pawns.iter().any(|&p| p != pawn && distance(p) == 0) {
            facts.insert(Structure::Doubled(pawn.into()), 1);
        }
        if !enemy
            .pawns
            .iter()
            .any(|p| distance(p) <= 1 && rank(self.side, p) > r)
        {
            facts.insert(Structure::Passed(pawn.into()), 1);
        }
        if distance(self.king) <= 1 && r == rank(self.side, self.king) + 1 {
            facts.insert(
                Structure::KingCover {
                    king: self.king.into(),
                    pawn: pawn.into(),
                },
                1,
            );
        }
        let mut neighbors = self.pawns.iter().filter(|p| distance(p) == 1).peekable();
        if neighbors.peek().is_none() {
            facts.insert(Structure::Isolated(pawn.into()), 1);
        } else if neighbors.all(|p| rank(self.side, p) > r)
            && enemy.pawn_attacks.iter().any(|&s| {
                file(s) == f && rank(self.side, s) == r + 1 && !board.iter().any(|p| p.square == s)
            })
        {
            facts.insert(Structure::Backward(pawn.into()), 1);
        }
    }

    fn control(&self, enemy: &Self, facts: &mut BTreeMap<Structure, usize>) {
        for s in ["d4", "e4", "d5", "e5"] {
            facts.insert(
                Structure::CenterControl(s.into()),
                self.attacks.get(s).copied().unwrap_or(0),
            );
        }
        for &s in &self.pawn_attacks {
            if rank(self.side, s) >= 5 && !enemy.pawn_attacks.contains(s) {
                facts.insert(Structure::Space(s.into()), 1);
            }
        }
        for &s in enemy.attacks.keys() {
            let r = rank(self.side, s);
            if (3..=4).contains(&r)
                && !self
                    .pawns
                    .iter()
                    .any(|p| file(p).abs_diff(file(s)) == 1 && rank(self.side, p) < r)
            {
                facts.insert(Structure::WeakSquare(s.into()), 1);
            }
        }
    }
}

pub(super) fn extend(board: &[Placement], values: &mut BTreeMap<Key, usize>) {
    let white = Army::new(Side::White, board);
    let black = Army::new(Side::Black, board);
    for (us, enemy) in [(&white, &black), (&black, &white)] {
        let mut facts = BTreeMap::new();
        us.files(enemy, &mut facts);
        for pawn in &us.pawns {
            us.pawn_features(pawn, enemy, board, &mut facts);
        }
        us.control(enemy, &mut facts);
        for (feature, count) in facts {
            values.insert(
                Key::Structure {
                    side: us.side,
                    feature,
                },
                count,
            );
        }
    }
}
