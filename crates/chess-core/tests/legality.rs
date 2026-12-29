use chess_core::{ChessError, GameLine, MAX_FEN_BYTES, MAX_MOVE_BYTES, PositionSnapshot};
use proptest::prelude::*;

#[test]
fn standard_start_and_documented_manual_line() {
    let mut line = GameLine::default();
    assert_eq!(line.current().legal_moves().len(), 20);
    for san in ["e4", "e5", "Nf3"] {
        line.play_san(san).unwrap();
    }
    assert_eq!(
        line.current().fen(),
        "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"
    );
    assert_eq!(line.moves()[2].uci, "g1f3");
    // Notation and board facts do not assert that the e5 pawn can be won.
    assert_eq!(line.moves()[2].san, "Nf3");
}

#[test]
fn special_move_fixtures_preserve_prior_snapshots() {
    let fixtures = [
        (
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            "O-O",
            "e1g1",
            "r3k2r/8/8/8/8/8/8/R4RK1 b kq - 1 1",
        ),
        (
            "r3k2r/8/8/8/8/8/8/R4RK1 b kq - 1 1",
            "O-O-O",
            "e8c8",
            "2kr3r/8/8/8/8/8/8/R4RK1 w - - 2 2",
        ),
        (
            "7k/8/8/3pP3/8/8/8/7K w - d6 0 2",
            "exd6",
            "e5d6",
            "7k/8/3P4/8/8/8/8/7K b - - 0 2",
        ),
        (
            "7k/P7/8/8/8/8/8/7K w - - 0 1",
            "a8=N",
            "a7a8n",
            "N6k/8/8/8/8/8/8/7K b - - 0 1",
        ),
    ];
    for (fen, san, uci, expected) in fixtures {
        let before = PositionSnapshot::from_fen(fen).unwrap();
        let (after, notation) = before.play_san(san).unwrap();
        assert_eq!(notation.uci, uci);
        assert_eq!(notation.san, san);
        assert_eq!(after.fen(), expected);
        assert_eq!(before.fen(), fen);
        assert_eq!(before.play_uci(uci).unwrap().0.fen(), expected);
        let mut line = GameLine::new(before);
        line.play_uci(uci).unwrap();
        line.undo().unwrap();
        assert_eq!(line.current().fen(), fen);
    }
}

#[test]
fn illegal_special_moves_and_ambiguous_san_are_rejected() {
    let fixtures = [
        // En passant would expose the white king to the e8 rook.
        ("k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "exd6", "e5d6"),
        // The king cannot castle through f1, attacked by the f3 rook.
        ("r3k2r/8/8/8/8/5r2/8/R3K2R w KQkq - 0 1", "O-O", "e1g1"),
        // A pawn must promote on reaching the last rank.
        ("7k/P7/8/8/8/8/8/7K w - - 0 1", "a8", "a7a8"),
    ];
    for (fen, san, uci) in fixtures {
        let mut line = GameLine::new(PositionSnapshot::from_fen(fen).unwrap());
        assert!(line.play_san(san).is_err());
        assert!(line.play_uci(uci).is_err());
        assert_eq!(line.current().fen(), fen);
        assert!(line.moves().is_empty());
    }
    let position = PositionSnapshot::from_fen("7k/8/8/8/8/8/8/KN3N2 w - - 0 1").unwrap();
    assert!(matches!(
        position.play_san("Nd2"),
        Err(ChessError::IllegalMove)
    ));
    assert_eq!(position.play_san("Nbd2").unwrap().1.uci, "b1d2");
}

#[test]
fn rejected_manual_input_is_atomic_and_has_typed_errors() {
    let mut line = GameLine::default();
    let before = line.current().fen();
    for (input, expected) in [
        ("e5", ChessError::IllegalMove),
        ("e4+", ChessError::IncorrectCheckSuffix),
        ("e4#", ChessError::IncorrectCheckSuffix),
        ("--", ChessError::IllegalMove),
        ("<script>", ChessError::InvalidNotation),
    ] {
        assert_eq!(line.play_san(input), Err(expected));
        assert_eq!(line.current().fen(), before);
        assert!(line.moves().is_empty());
    }
    for input in ["0000", "e2e5", "e7e5"] {
        assert!(line.play_uci(input).is_err());
    }
    assert_eq!(line.undo(), Err(ChessError::NoPreviousPosition));
    assert_eq!(line.current().fen(), before);
}

#[test]
fn malformed_illegal_and_oversized_input_is_rejected() {
    for fen in [
        "",
        "not a FEN",
        "8/8/8/8/8/8/8/8 w - - 0 1",
        "8/8/8/8/8/8/4k3/4K3 w - - 0 1",
        "7k/8/8/8/8/8/8/4K2R w - - 0 1",
        "7k/8/8/8/8/8/8/7K w K - 0 1",
        "7k/8/8/8/8/8/8/7K w - - 0 1 extra",
    ] {
        assert!(
            matches!(PositionSnapshot::from_fen(fen), Err(ChessError::InvalidFen)),
            "{fen}"
        );
    }
    assert!(matches!(
        PositionSnapshot::from_fen(&"x".repeat(MAX_FEN_BYTES + 1)),
        Err(ChessError::InputTooLong)
    ));
    let mut line = GameLine::default();
    let oversized = "x".repeat(MAX_MOVE_BYTES + 1);
    assert_eq!(line.play_san(&oversized), Err(ChessError::InputTooLong));
    assert_eq!(line.play_uci(&oversized), Err(ChessError::InputTooLong));
    assert!(line.moves().is_empty());
}

#[test]
fn a_fen_root_has_no_invented_history_or_source_normalization_claim() {
    let raw = " 7k/8/8/8/8/8/8/7K   b - - 17 42 ";
    let mut line = GameLine::new(PositionSnapshot::from_fen(raw).unwrap());
    assert_eq!(line.current().fen(), "7k/8/8/8/8/8/8/7K b - - 17 42");
    assert_eq!(line.repetition_occurrences(), 1);
    assert!(line.moves().is_empty());
    assert_eq!(line.undo(), Err(ChessError::NoPreviousPosition));
    assert_eq!(raw, " 7k/8/8/8/8/8/8/7K   b - - 17 42 ");
}

#[test]
fn repetition_counts_path_positions_not_fen_clocks() {
    let mut line = GameLine::default();
    for _ in 0..2 {
        for san in ["Nf3", "Nf6", "Ng1", "Ng8"] {
            line.play_san(san).unwrap();
        }
    }
    assert_eq!(line.repetition_occurrences(), 3);
    assert!(line.current().fen().ends_with("8 5"));
    line.undo().unwrap();
    assert_eq!(line.repetition_occurrences(), 2);
}

#[test]
fn repetition_respects_lost_castling_rights() {
    let root = PositionSnapshot::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
    let mut line = GameLine::new(root);
    for san in ["Kf1", "Kf8", "Ke1", "Ke8"] {
        line.play_san(san).unwrap();
    }
    assert_eq!(line.repetition_occurrences(), 1);
}

#[test]
fn repetition_uses_legal_en_passant_not_raw_fen_equality() {
    let (root, _) = PositionSnapshot::default().play_san("e4").unwrap();
    assert!(root.fen().contains(" e3 "));
    let mut line = GameLine::new(root);
    for san in ["Nf6", "Nf3", "Ng8", "Ng1"] {
        line.play_san(san).unwrap();
    }
    // No black pawn could capture on e3 in the root: the positions repeat.
    assert_eq!(line.repetition_occurrences(), 2);

    let root = PositionSnapshot::from_fen("7k/8/8/8/3pP3/8/8/7K b - e3 0 1").unwrap();
    let mut line = GameLine::new(root);
    for san in ["Kh7", "Kh2", "Kh8", "Kh1"] {
        line.play_san(san).unwrap();
    }
    // Here the initial en passant capture was legal and has now expired.
    assert_eq!(line.repetition_occurrences(), 1);
}

#[test]
fn checkmate_stalemate_and_check_suffix() {
    let mut line = GameLine::default();
    for san in ["f3", "e5", "g4", "Qh4#"] {
        line.play_san(san).unwrap();
    }
    assert!(line.current().is_checkmate());
    assert!(!line.current().is_stalemate());
    assert!(line.current().legal_moves().is_empty());
    let before = line.current().fen();
    assert!(line.play_uci("e1f2").is_err());
    assert_eq!(line.current().fen(), before);
    line.undo().unwrap();
    assert!(!line.current().is_checkmate());
    assert_eq!(line.play_san("Qh4").unwrap().san, "Qh4#");

    let stalemate = PositionSnapshot::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    assert!(stalemate.is_stalemate());
    assert!(!stalemate.is_checkmate());
    assert!(stalemate.legal_moves().is_empty());
}

proptest! {
    #[test]
    fn legal_paths_round_trip_san_uci_fen_and_undo(
        choices in prop::collection::vec(any::<usize>(), 0..64)
    ) {
        let mut line = GameLine::default();
        let mut snapshots = vec![line.current().fen()];
        for choice in choices {
            let legal = line.current().legal_moves();
            if legal.is_empty() {
                break;
            }
            let notation = &legal[choice % legal.len()];
            let (uci_after, uci_notation) = line.current().play_uci(&notation.uci).unwrap();
            let (san_after, san_notation) = line.current().play_san(&notation.san).unwrap();
            prop_assert_eq!(&uci_notation, notation);
            prop_assert_eq!(&san_notation, notation);
            prop_assert_eq!(uci_after.fen(), san_after.fen());
            line.play_san(&notation.san).unwrap();
            let fen = line.current().fen();
            prop_assert_eq!(PositionSnapshot::from_fen(&fen).unwrap().fen(), fen.as_str());
            snapshots.push(fen);
        }
        while snapshots.len() > 1 {
            snapshots.pop();
            line.undo().unwrap();
            prop_assert_eq!(line.current().fen(), snapshots.last().unwrap().as_str());
        }
        prop_assert!(line.moves().is_empty());
        prop_assert_eq!(line.undo(), Err(ChessError::NoPreviousPosition));
    }
}
