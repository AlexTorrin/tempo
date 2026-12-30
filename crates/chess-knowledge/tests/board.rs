use chess_core::{ChessError, GameLine, PositionSnapshot};
use chess_knowledge::{Comparison, Confidence, Key, Side, compare};

fn replay(fen: &str, uci: &str) -> Comparison {
    let root = GameLine::new(PositionSnapshot::from_fen(fen).unwrap());
    compare(7, &root, uci).unwrap()
}

fn occupancy(piece: char, square: &str) -> Key {
    Key::Occupies {
        piece,
        square: square.into(),
    }
}

fn changed(c: &Comparison, key: Key, before: Option<usize>, after: Option<usize>) {
    let fact = c.changes.iter().find(|f| f.id.key == key).unwrap();
    assert_eq!((fact.before, fact.after), (before, after));
}

#[test]
fn knight_attacks_without_proving_a_win() {
    let mut line = GameLine::default();
    line.play_san("e4").unwrap();
    line.play_san("e5").unwrap();
    let c = compare(3, &line, "g1f3").unwrap();
    assert_eq!(c.played.san, "Nf3");
    assert_eq!(line.current().fen(), c.before.position.fen());
    assert_eq!(c.before.values[&Key::Mobility(Side::White)], 29);
    assert_eq!(c.after.values[&Key::Mobility(Side::Black)], 29);
    changed(&c, occupancy('N', "g1"), Some(1), None);
    changed(&c, occupancy('N', "f3"), None, Some(1));
    let attack = Key::Attacks {
        piece: 'N',
        from: "f3".into(),
        to: "e5".into(),
    };
    changed(&c, attack.clone(), None, Some(1));
    let f = c.changes.iter().find(|f| f.id.key == attack).unwrap();
    assert_eq!(f.confidence, Confidence::Geometric);
    assert_eq!(f.id.node_id, 3);
    assert_eq!(f.id.key.affected_side(), Side::White);
    assert_eq!(c.changes, compare(3, &line, "g1f3").unwrap().changes);
    assert!(
        !c.changes
            .iter()
            .any(|f| matches!(f.id.key, Key::Material(_) | Key::LegalCapture { .. }))
    );
    println!(
        "{}: {:?}; black pawns: {}",
        c.played.san,
        f,
        c.after.values[&Key::Material('p')]
    );
}

#[test]
fn pinned_defender_cannot_recapture() {
    for (rank, legal) in [("k3r3", false), ("k4r2", true)] {
        let c = replay(&format!("{rank}/8/8/8/1b6/2P5/4N3/4K3 b - - 0 1"), "b4c3");
        let defense = Key::Defends {
            piece: 'N',
            from: "e2".into(),
            target: 'P',
            to: "c3".into(),
        };
        changed(&c, defense, Some(1), None);
        let capture = Key::LegalCapture {
            piece: 'N',
            uci: "e2c3".into(),
            victim: 'b',
            square: "c3".into(),
        };
        assert_eq!(c.after.values.contains_key(&capture), legal);
        println!("{rank}: knight defends c3, legal Nxc3 = {legal}");
    }
}

#[test]
fn en_passant_removes_the_actual_victim_and_opens_a_line() {
    let c = replay("7k/8/8/R2pP3/8/8/8/4K3 w - d6 0 1", "e5d6");
    changed(
        &c,
        Key::LegalCapture {
            piece: 'P',
            uci: "e5d6".into(),
            victim: 'p',
            square: "d5".into(),
        },
        Some(1),
        None,
    );
    changed(&c, occupancy('p', "d5"), Some(1), None);
    changed(&c, occupancy('P', "d6"), None, Some(1));
    changed(
        &c,
        Key::Attacks {
            piece: 'R',
            from: "a5".into(),
            to: "h5".into(),
        },
        None,
        Some(1),
    );
}

#[test]
fn castling_and_capture_promotion_update_both_pieces() {
    let c = replay("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1");
    changed(&c, occupancy('K', "g1"), None, Some(1));
    changed(&c, occupancy('R', "f1"), None, Some(1));
    let c = replay("4k3/8/8/8/8/8/1p6/R3K3 b - - 0 1", "b2a1n");
    changed(&c, Key::Material('p'), Some(1), None);
    changed(&c, Key::Material('R'), Some(1), None);
    changed(&c, Key::Material('n'), None, Some(1));
    assert_eq!(c.after.values[&Key::Mobility(Side::White)], 0);
    assert_eq!(
        c.before
            .values
            .keys()
            .filter(|k| matches!(k, Key::LegalCapture { .. }))
            .count(),
        4
    );
}

#[test]
fn illegal_and_automatic_endings_produce_no_comparison() {
    let mut line = GameLine::default();
    assert_eq!(
        compare(1, &line, "e2e5").unwrap_err(),
        ChessError::IllegalMove
    );
    for _ in 0..4 {
        for san in ["Nf3", "Nf6", "Ng1", "Ng8"] {
            line.play_san(san).unwrap();
        }
    }
    assert!(line.current().play_uci("e2e4").is_ok());
    assert_eq!(
        compare(17, &line, "e2e4").unwrap_err(),
        ChessError::IllegalMove
    );
    assert_eq!(line.moves().len(), 16);
}
