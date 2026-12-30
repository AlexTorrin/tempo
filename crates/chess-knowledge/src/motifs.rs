use crate::{Key, Side};
use chess_core::Placement;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Man {
    pub piece: char,
    pub square: String,
}

impl From<&Placement> for Man {
    fn from(p: &Placement) -> Self {
        Self {
            piece: p.piece,
            square: p.square.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Motif {
    Fork,
    Pin,
    Skewer,
    Overload,
    Hanging,
    Outpost,
}

fn priority(piece: char) -> u8 {
    match piece.to_ascii_lowercase() {
        'k' => 10,
        'q' => 9,
        'r' => 5,
        'b' | 'n' => 3,
        _ => 1,
    }
}

fn offset(from: &Placement, to: &Placement) -> (i16, i16) {
    let a = from.square.as_bytes();
    let b = to.square.as_bytes();
    (
        i16::from(b[0]) - i16::from(a[0]),
        i16::from(b[1]) - i16::from(a[1]),
    )
}

// The front piece is already on an unobstructed attack ray.
fn behind<'a>(
    board: &'a [Placement],
    source: &Placement,
    front: &Placement,
) -> Option<&'a Placement> {
    let (x, y) = offset(source, front);
    let (dx, dy) = (x.signum(), y.signum());
    board
        .iter()
        .filter_map(|p| {
            let (a, b) = offset(front, p);
            let distance = a * dx + b * dy;
            (a * dy == b * dx && distance > 0).then_some((distance, p))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, p)| p)
}

fn friendly(a: &Placement, b: &Placement) -> bool {
    Side::of(a.piece) == Side::of(b.piece)
}

fn outpost(source: &Placement, board: &[Placement]) -> bool {
    let direction = if source.piece.is_ascii_uppercase() {
        1
    } else {
        -1
    };
    let rank = source.square.as_bytes()[1];
    matches!(source.piece.to_ascii_lowercase(), 'b' | 'n')
        && (if direction == 1 {
            rank >= b'5'
        } else {
            rank <= b'4'
        })
        && !board.iter().any(|pawn| {
            let (x, y) = offset(source, pawn);
            pawn.piece.eq_ignore_ascii_case(&'p')
                && !friendly(source, pawn)
                && x.abs() == 1
                && y * direction > 0
        })
}

pub(super) fn extend(board: &[Placement], values: &mut BTreeMap<Key, usize>) {
    for source in board {
        let mut add = |kind, targets: Vec<Man>| {
            values.insert(
                Key::Candidate {
                    kind,
                    source: source.into(),
                    targets,
                },
                1,
            );
        };
        let (friends, enemies): (Vec<_>, Vec<_>) = board
            .iter()
            .filter(|p| p.attacks.contains(&source.square))
            .partition(|p| friendly(source, p));
        if friends.is_empty() && !enemies.is_empty() && !source.piece.eq_ignore_ascii_case(&'k') {
            add(Motif::Hanging, enemies.into_iter().map(Man::from).collect());
        }
        let pawns: Vec<_> = friends
            .iter()
            .copied()
            .filter(|p| p.piece.eq_ignore_ascii_case(&'p'))
            .map(Man::from)
            .collect();
        if !pawns.is_empty() && outpost(source, board) {
            add(Motif::Outpost, pawns);
        }
        let mut attacked = vec![];
        let mut defended = vec![];
        for target in board.iter().filter(|p| source.attacks.contains(&p.square)) {
            if friendly(source, target) {
                if !target.piece.eq_ignore_ascii_case(&'k') && sole_guard(source, target, board) {
                    defended.push(target.into());
                }
            } else {
                attacked.push(target.into());
                if let Some((kind, back)) = ray(source, target, board) {
                    add(kind, vec![target.into(), back.into()]);
                }
            }
        }
        if attacked.len() >= 2 {
            add(Motif::Fork, attacked);
        }
        if defended.len() >= 2 {
            add(Motif::Overload, defended);
        }
    }
}

fn sole_guard(source: &Placement, target: &Placement, board: &[Placement]) -> bool {
    let mut threatened = false;
    for p in board
        .iter()
        .filter(|p| p.square != source.square && p.attacks.contains(&target.square))
    {
        if friendly(target, p) {
            return false;
        }
        threatened = true;
    }
    threatened
}

fn ray<'a>(
    source: &Placement,
    target: &Placement,
    board: &'a [Placement],
) -> Option<(Motif, &'a Placement)> {
    if !matches!(source.piece.to_ascii_lowercase(), 'b' | 'r' | 'q') {
        return None;
    }
    let back = behind(board, source, target)?;
    if !friendly(target, back) {
        return None;
    }
    let kind = match priority(target.piece).cmp(&priority(back.piece)) {
        std::cmp::Ordering::Less => Motif::Pin,
        std::cmp::Ordering::Greater => Motif::Skewer,
        std::cmp::Ordering::Equal => return None,
    };
    Some((kind, back))
}
