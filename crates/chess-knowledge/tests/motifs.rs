use chess_core::{GameLine, PositionSnapshot};
use chess_knowledge::{Comparison, Confidence, Key, Motif, compare};

fn play(fen: &str, uci: &str) -> Comparison {
    let root = GameLine::new(PositionSnapshot::from_fen(fen).unwrap());
    compare(9, &root, uci).unwrap()
}

fn targets(board: &Comparison, motif: Motif, square: &str) -> Vec<String> {
    board
        .after
        .values
        .keys()
        .filter_map(|key| match key {
            Key::Candidate {
                kind,
                source,
                targets,
            } if *kind == motif && source.square == square => {
                assert_eq!(
                    key.confidence(),
                    if motif == Motif::Outpost {
                        Confidence::Strategic
                    } else {
                        Confidence::Candidate
                    }
                );
                Some(targets.iter().map(|p| p.square.clone()))
            }
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn fork_is_only_a_candidate_and_highlights_are_bounded() {
    let c = play("7k/8/2r1r3/8/8/1N6/8/K7 w - - 0 1", "b3d4");
    assert_eq!(targets(&c, Motif::Fork, "d4"), ["c6", "e6"]);
    assert_eq!(c.highlights().len(), 3);
    assert!(matches!(
        c.highlights()[0].id.key,
        Key::Candidate {
            kind: Motif::Fork,
            ..
        }
    ));
    assert!(c.changes.len() > c.highlights().len());
}

#[test]
fn slider_stops_at_the_second_occupant() {
    let pin = play("4k3/8/4n3/8/8/8/8/K2R4 w - - 0 1", "d1e1");
    assert_eq!(targets(&pin, Motif::Pin, "e1"), ["e6", "e8"]);
    let blocked = play("4k3/4P3/4n3/8/8/8/8/K2R4 w - - 0 1", "d1e1");
    assert!(targets(&blocked, Motif::Pin, "e1").is_empty());
    let skewer = play("4r3/8/4k3/8/8/8/8/K2R4 w - - 0 1", "d1e1");
    assert_eq!(targets(&skewer, Motif::Skewer, "e1"), ["e6", "e8"]);
}

#[test]
fn overload_requires_two_threatened_sole_defenses() {
    let c = play("2r1r1k1/8/8/8/8/2B1B3/3P4/K7 w - - 0 1", "a1a2");
    assert_eq!(targets(&c, Motif::Overload, "d2"), ["c3", "e3"]);
    assert!(targets(&c, Motif::Hanging, "c3").is_empty());
    let c = play("2r1r1k1/8/8/8/8/2B1B3/3P4/K7 w - - 0 1", "d2d3");
    assert_eq!(targets(&c, Motif::Hanging, "c3"), ["c8"]);
    assert!(targets(&c, Motif::Overload, "d3").is_empty());
}

#[test]
fn outpost_requires_support_and_no_future_pawn_challenge() {
    let c = play("7k/8/8/8/2P2N2/8/8/K7 w - - 0 1", "f4d5");
    assert_eq!(targets(&c, Motif::Outpost, "d5"), ["c4"]);
    let challenged = play("7k/4p3/8/8/2P2N2/8/8/K7 w - - 0 1", "f4d5");
    assert!(targets(&challenged, Motif::Outpost, "d5").is_empty());
}
