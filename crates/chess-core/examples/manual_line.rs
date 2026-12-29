use chess_core::{ChessError, GameLine};

fn main() -> Result<(), ChessError> {
    let mut line = GameLine::default();
    for san in ["e4", "e5", "Nf3"] {
        let notation = line.play_san(san)?;
        println!("{} ({})", notation.san, notation.uci);
    }
    let before = line.current().fen();
    println!("Position: {before}");
    let rejected = line.play_uci("e8e1");
    assert_eq!(rejected, Err(ChessError::IllegalMove));
    assert_eq!(line.current().fen(), before);
    assert_eq!(line.moves().len(), 3);
    println!("Rejected illegal e8e1; position and history unchanged.");
    let undone = line.undo()?;
    println!("Undid {}: {}", undone.san, line.current().fen());
    Ok(())
}
