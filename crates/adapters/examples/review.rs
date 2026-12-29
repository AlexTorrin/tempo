use analysis::{CLASSIFIER, review};
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let installation = Installation {
        executable: std::env::args_os().nth(1).ok_or(Error::Executable)?.into(),
        networks: vec![],
    };
    let dir = tempfile::tempdir()?;
    let db = adapters::Library::open(dir.path())
        .await
        .map_err(|_| Error::Storage)?;
    let queue = Queue::pinned(installation, db.engine_cache(), 1, 16).await?;
    let mut request = Request {
        nodes: 20_000,
        ..Request::default()
    };
    request.line.play_san("e4").unwrap();
    let result = review(
        &queue,
        Priority::Interactive,
        request,
        "f7f6",
        &CancellationToken::new(),
    )
    .await?;
    println!("{CLASSIFIER} after e4, Black plays f7f6: {result:#?}");
    Ok(())
}
