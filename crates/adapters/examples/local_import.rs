use adapters::Library;
use game_library::{Decision, Format, Import, LibraryStore};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let raw = "1.e4 (1.d4) e5 *\n\n1.e5 *\n\n1.c4 *";
    let import = Import::prepare(Format::Pgn, "demo.pgn", raw).expect("bounded demo input");
    let db = Library::open(dir.path()).await?;
    let first = db.save(&import).await?;
    println!("First import: {first:?}");
    db.close().await;

    let reopened = Library::open(dir.path()).await?;
    let retry = reopened.save(&import).await?;
    println!("After reopening: {retry:?}");
    assert_eq!(first[0].game_id, retry[0].game_id);
    assert_eq!(retry[0].decision, Decision::Duplicate);
    assert!(matches!(
        retry[1].decision,
        Decision::Rejected { ply: 1, .. }
    ));
    assert_eq!(retry[2].decision, Decision::Duplicate);
    reopened.close().await;
    Ok(())
}
