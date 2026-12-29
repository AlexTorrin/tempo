use chess_core::GameLine;
use engine::{CancellationToken, Error, Settings, search};
use std::path::PathBuf;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let path = PathBuf::from(std::env::args_os().nth(1).ok_or(Error::Executable)?);
    let mut line = GameLine::default();
    line.play_san("e4").unwrap();
    let settings = Settings {
        multipv: 3,
        ..Settings::default()
    };
    let candidates = ["c7c5", "e7e5"];
    let result = search(
        &path,
        settings,
        &line,
        20_000,
        &candidates,
        &CancellationToken::new(),
    )
    .await?;
    assert!(!result.white_to_move);
    assert_eq!(result.iteration.lines.len(), 2);
    for pv in &result.iteration.lines {
        assert!(candidates.contains(&pv.moves[0].as_str()));
        if let Some(wdl) = pv.wdl {
            println!(
                "{}: Black engine expectation {} bp",
                pv.moves[0],
                wdl.expectation_basis_points()
            );
        }
        let mut replay = line.clone();
        for m in &pv.moves {
            replay.play_uci(m).unwrap();
        }
    }
    println!("{result:?}");
    Ok(())
}
