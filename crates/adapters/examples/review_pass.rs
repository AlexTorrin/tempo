use adapters::Library;
use analysis::Pass;
use engine::{CancellationToken, Error, Installation, Queue, Settings};
use game_library::{Format, Import, LibraryStore};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let installation = Installation {
        executable: std::env::args_os().nth(1).ok_or(Error::Executable)?.into(),
        networks: vec![],
    };
    let dir = tempfile::tempdir()?;
    let open = || async { Library::open(dir.path()).await.map_err(|_| Error::Storage) };
    let db = open().await?;
    let game = Import::prepare(Format::Pgn, "demo", "1.e4 (1.d4) f6 *").unwrap();
    db.save(&game).await.map_err(|_| Error::Storage)?;
    let queue = Queue::pinned(installation, db.engine_cache(), 1, 16).await?;
    let cancel = CancellationToken::new();
    let pass = |mode, nodes| db.review_pass(1, &queue, mode, Settings::default(), nodes, &cancel);
    let tick = || db.quick_tick(&queue, Settings::default(), 20_000, &cancel);
    assert_eq!(tick().await?, Some(1));
    assert_eq!(tick().await?, None);
    println!("Automatic quick pass completed for record 1; queue empty");
    assert_eq!(pass(Pass::Quick, 20_000).await?, 0);
    let quick = db.review_report(1).await?;
    let node = quick.plies[1].after;
    pass(
        Pass::Deep {
            bookmarks: vec![node],
        },
        30_000,
    )
    .await?;
    let deep = db.review_report(1).await?;
    assert_eq!(pass(Pass::Refresh { node }, 30_000).await?, 1);
    db.close().await;
    let reopened = open().await?.review_report(1).await?;
    println!("White {:?}, Black {:?}", reopened.white, reopened.black);
    for (stage, report) in [("quick", quick), ("deep", deep), ("reopened", reopened)] {
        let review = report.plies[1].review.as_ref().unwrap();
        println!(
            "{stage}: f6 root={} target={} {:?}",
            review.root.id,
            review.budget(),
            review.assessment
        );
    }
    Ok(())
}
