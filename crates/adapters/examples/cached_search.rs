use adapters::Library;
use engine::{CancellationToken, Error, Installation, Priority, Queue, Request};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let installation = Installation {
        executable: std::env::args_os().nth(1).ok_or(Error::Executable)?.into(),
        networks: vec![],
    };
    let dir = tempfile::tempdir()?;
    let db = Library::open(dir.path())
        .await
        .map_err(|_| Error::Storage)?;
    let queue = Queue::start(installation, db.engine_cache(), 1, 16)?;
    for nodes in [20_000, 20_000, 30_000] {
        let request = Request {
            nodes,
            ..Request::default()
        };
        let run = queue
            .submit(Priority::Interactive, request, &CancellationToken::new())
            .await?;
        println!(
            "target={nodes} id={} cached={} depth={} pv={:?}",
            run.id, run.cached, run.evidence.iteration.depth, run.evidence.iteration.lines[0].moves
        );
    }
    Ok(())
}
