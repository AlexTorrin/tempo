use game_library::parse_pgn;

fn main() -> Result<(), game_library::BatchError> {
    let raw = include_str!("../tests/fixtures/neighbors.pgn");
    let batch = parse_pgn("neighbors.pgn", raw)?;
    for (index, record) in batch.records.iter().enumerate() {
        match &record.parsed {
            Ok(game) => println!(
                "Game {}: moves={}, root choices={}",
                index + 1,
                game.nodes.len() - 1,
                game.nodes[0].children.len()
            ),
            Err(error) => println!(
                "{}: game {}, ply {}: {:?}",
                error.file, error.game, error.ply, error.problem
            ),
        }
    }
    assert_eq!(batch.records.iter().map(|r| r.raw).collect::<String>(), raw);
    println!("Preserved {} original bytes", raw.len());
    Ok(())
}
