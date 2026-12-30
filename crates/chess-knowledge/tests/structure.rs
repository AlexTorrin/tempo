use chess_core::{GameLine, PositionSnapshot};
use chess_knowledge::{Comparison, Confidence, Key, Side, Structure, Structure::*, compare};

fn replay(fen: &str, uci: &str) -> Comparison {
    let line = GameLine::new(PositionSnapshot::from_fen(fen).unwrap());
    compare(9, &line, uci).unwrap()
}

fn key(side: Side, feature: Structure) -> Key {
    Key::Structure { side, feature }
}

#[test]
fn mirrored_advance_changes_cover_center_and_strategic_candidates() {
    for (side, fen, uci, king, pawn, hole, center) in [
        (
            Side::White,
            "4k3/8/8/8/2pP1p2/8/4P3/4K3 w - - 0 1",
            "e2e4",
            "e1",
            "e2",
            "d3",
            "d5",
        ),
        (
            Side::Black,
            "4k3/4p3/8/2Pp1P2/8/8/8/4K3 b - - 0 1",
            "e7e5",
            "e8",
            "e7",
            "d6",
            "d4",
        ),
    ] {
        let c = replay(fen, uci);
        for (feature, before, after, confidence) in [
            (
                KingCover {
                    king: king.into(),
                    pawn: pawn.into(),
                },
                Some(1),
                None,
                Confidence::Geometric,
            ),
            (Backward(pawn.into()), Some(1), None, Confidence::Strategic),
            (
                WeakSquare(hole.into()),
                None,
                Some(1),
                Confidence::Strategic,
            ),
            (
                CenterControl(center.into()),
                Some(0),
                Some(1),
                Confidence::Geometric,
            ),
            (Space(center.into()), None, Some(1), Confidence::Strategic),
        ] {
            let k = key(side, feature);
            let change = c.changes.iter().find(|f| f.id.key == k).unwrap();
            assert_eq!(change.id.extractor_version, "board-v3");
            assert_eq!(change.id.key.affected_side(), side);
            assert_eq!(
                (change.before, change.after, change.confidence),
                (before, after, confidence)
            );
            println!("{uci}: {change:?}");
        }
    }
}

#[test]
fn edge_capture_splits_islands_and_leaves_doubled_passers() {
    for (side, enemy, fen, uci, pawns) in [
        (
            Side::White,
            Side::Black,
            "4k3/8/8/8/8/p7/PPP5/4K3 w - - 0 1",
            "b2a3",
            ["a2", "a3"],
        ),
        (
            Side::Black,
            Side::White,
            "4k3/ppp5/P7/8/8/8/8/4K3 b - - 0 1",
            "b7a6",
            ["a7", "a6"],
        ),
    ] {
        let c = replay(fen, uci);
        let old = &c.before.values;
        let new = &c.after.values;
        assert_eq!(old[&key(side, PawnIslands)], 1);
        assert_eq!(new[&key(side, PawnIslands)], 2);
        assert_eq!(new[&key(enemy, PawnIslands)], 0);
        assert!(!old.contains_key(&key(side, Passed(pawns[0].into()))));
        assert!(!old.contains_key(&key(side, Isolated(pawns[0].into()))));
        for p in pawns {
            for feature in [Doubled(p.into()), Passed(p.into()), Isolated(p.into())] {
                assert_eq!(new[&key(side, feature)], 1);
            }
        }
        assert!(old.contains_key(&key(enemy, SemiOpenFile('b'))));
        assert!(!new.contains_key(&key(enemy, SemiOpenFile('b'))));
        assert!(new.contains_key(&key(enemy, SemiOpenFile('a'))));
        for actor in [side, enemy] {
            assert!(new.contains_key(&key(actor, OpenFile('b'))));
            assert!(!new.contains_key(&key(actor, OpenFile('a'))));
        }
    }
}

#[test]
fn potential_support_and_contested_space_limit_interpretations() {
    let c = replay("4k3/8/2p5/2p3n1/4Pp2/8/3PP3/4K3 w - - 0 1", "e1f1");
    let has = |feature| c.before.values.contains_key(&key(Side::White, feature));
    // d2 can eventually cover e4, and already covers e3.
    assert!(!has(WeakSquare("e4".into())));
    assert!(!has(Backward("e2".into())));
    assert!(!has(Space("d5".into())));
    assert!(has(Space("f5".into())));
    assert!(!has(Passed("d2".into())));
}
