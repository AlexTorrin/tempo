use game_library::{
    TemporaryAction as A, TemporaryBoard, TemporaryError as E, TemporaryView, parse_pgn,
};

fn act(board: &mut TemporaryBoard, action: A) -> TemporaryView {
    board.apply(board.revision(), action).unwrap()
}

fn play(board: &mut TemporaryBoard, uci: &str) -> TemporaryView {
    act(board, A::Play(uci.into()))
}

#[test]
fn navigation_retains_every_branch_and_never_uses_source_ids() {
    let mut board = TemporaryBoard::default();
    let root = board.view();
    assert_eq!((root.revision, root.node, root.black), (0, 0, false));
    assert_eq!(root.position.legal.len(), 20);
    assert_eq!(root.path.len(), 1);
    assert!(root.path[0].san.is_none());
    let e4 = play(&mut board, "e2e4");
    let e5 = play(&mut board, "e7e5");
    act(&mut board, A::Back);
    let c5 = play(&mut board, "c7c5");
    act(&mut board, A::First);
    let d4 = play(&mut board, "d2d4");
    let edges = d4.variations.as_ref().unwrap();
    assert_eq!(edges.len(), 4);
    assert_eq!(
        (edges[2].0, edges[2].1.node, edges[2].2.as_str()),
        (e4.node, c5.node, "c7c5")
    );
    let pgn = board.pgn(board.revision()).unwrap();

    act(&mut board, A::First);
    let root = board.view();
    assert_eq!(
        root.children.iter().map(|n| n.node).collect::<Vec<_>>(),
        [e4.node, d4.node]
    );
    assert_eq!(act(&mut board, A::Forward).node, e4.node);
    assert_eq!(act(&mut board, A::Forward).node, e5.node);
    assert_eq!(
        act(&mut board, A::Select(c5.node)).path[2].san.as_deref(),
        Some("c5")
    );
    act(&mut board, A::Back);
    assert_eq!(play(&mut board, "c7c5").node, c5.node);
    assert!(act(&mut board, A::Flip).black);
    assert_eq!(board.pgn(board.revision()).unwrap(), pgn);

    let batch = parse_pgn("temporary", &pgn).unwrap();
    let game = batch.records[0].parsed.as_ref().unwrap();
    assert_eq!(game.result, "*");
    assert_eq!(game.tags["TempoHypotheses"], "1,2,3,4");
    let sans: Vec<_> = game
        .nodes
        .iter()
        .filter_map(|n| n.played.as_ref().map(|m| m.san.as_str()))
        .collect();
    assert_eq!(sans, ["e4", "d4", "e5", "c5"]);
}

#[test]
fn failures_leave_revision_tree_orientation_and_cursor_unchanged() {
    let mut board = TemporaryBoard::default();
    assert_eq!(board.pgn(0), Err(E::Empty));
    play(&mut board, "e2e4");
    let before = format!("{:?}", board.view());
    let pgn = board.pgn(board.revision()).unwrap();
    for (revision, action, error) in [
        (0, A::Flip, E::Conflict),
        (0, A::Play("e7e5".into()), E::Conflict),
        (1, A::Play("e2e4".into()), E::Illegal),
        (1, A::Play("x".repeat(17)), E::Illegal),
        (1, A::Select(usize::MAX), E::Missing),
    ] {
        assert_eq!(board.apply(revision, action).unwrap_err(), error);
        assert_eq!(format!("{:?}", board.view()), before);
        assert_eq!(board.pgn(board.revision()).unwrap(), pgn);
    }
    assert_eq!(board.pgn(0), Err(E::Conflict));
    let new_session = TemporaryBoard::default();
    assert_eq!(
        new_session.view().position.fen,
        chess_core::PositionSnapshot::default().fen()
    );
    assert_eq!(new_session.pgn(0), Err(E::Empty));
}

#[test]
fn special_moves_come_from_chess_core_and_round_trip() {
    for (moves, last) in [
        ("e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1", "O-O"),
        ("e2e4 a7a6 e4e5 d7d5 e5d6", "exd6"),
        ("a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2 b7a8n", "bxa8=N"),
    ] {
        let mut board = TemporaryBoard::default();
        for uci in moves.split_whitespace() {
            play(&mut board, uci);
        }
        let view = board.view();
        assert_eq!(view.path.last().unwrap().san.as_deref(), Some(last));
        let pgn = board.pgn(view.revision).unwrap();
        let batch = parse_pgn("special", &pgn).unwrap();
        let game = batch.records[0].parsed.as_ref().unwrap();
        assert_eq!(game.nodes.last().unwrap().position.fen(), view.position.fen);
    }
}

#[test]
fn deeply_nested_branches_are_rejected_before_an_unsavable_tree_exists() {
    let mut board = TemporaryBoard::default();
    // At every ply create a first child, then continue a side variation. The
    // reversible knight cycle makes each additional nesting level legal.
    for ply in 0..game_library::MAX_DEPTH {
        let parent = board.view().node;
        let (first, side) = [
            ("a2a3", "g1f3"),
            ("a7a6", "g8f6"),
            ("a2a3", "f3g1"),
            ("a7a6", "f6g8"),
        ][ply % 4];
        play(&mut board, first);
        act(&mut board, A::Select(parent));
        play(&mut board, side);
    }
    let parent = board.view().node;
    play(&mut board, "a2a3");
    act(&mut board, A::Select(parent));
    let before = board.pgn(board.revision()).unwrap();
    let revision = board.revision();
    assert_eq!(
        board.apply(revision, A::Play("g1f3".into())).unwrap_err(),
        E::Limit
    );
    assert_eq!(board.revision(), revision);
    assert_eq!(board.pgn(revision).unwrap(), before);
}
