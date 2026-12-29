use crate::{CancellationToken, Error, Evidence, Job, Settings, search};
use chess_core::GameLine;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use tokio::sync::{mpsc, oneshot};

/// Trusted installation manifest. List all active external default NNUE
/// files in role order; empty means weights embedded in the binary.
#[derive(Clone)]
pub struct Installation {
    pub executable: PathBuf,
    pub networks: Vec<PathBuf>,
}

fn fingerprint(path: &Path) -> Result<[u8; 32], Error> {
    if !path.is_absolute() || !path.is_file() {
        return Err(Error::Executable);
    }
    let mut file = File::open(path).map_err(|_| Error::Executable)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32768];
    loop {
        let n = file.read(&mut buffer).map_err(|_| Error::Executable)?;
        if n == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(&buffer[..n]);
    }
}

impl Installation {
    async fn identity(&self) -> Result<Vec<[u8; 32]>, Error> {
        let files = self.clone();
        tokio::task::spawn_blocking(move || {
            std::iter::once(&files.executable)
                .chain(&files.networks)
                .map(|file| fingerprint(file))
                .collect()
        })
        .await
        .map_err(|_| Error::Executable)?
    }
}

/// Only a verified engine search can construct a durable record.
pub struct Completed {
    key: String,
    value: String,
}

impl Completed {
    pub fn fields(&self) -> (&str, &str) {
        (&self.key, &self.value)
    }
}

/// The adapter owns durable IDs and returns only intact key/value pairs.
pub trait Cache: Send + Sync + 'static {
    fn latest(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<Option<(i64, String)>, Error>> + Send;
    fn append(&self, completed: Completed) -> impl Future<Output = Result<i64, Error>> + Send;
}

#[derive(Clone, Default)]
pub struct Request {
    pub settings: Settings,
    pub line: GameLine,
    pub nodes: u64,
    pub candidates: Vec<String>,
    pub refresh: bool,
}

#[derive(Debug)]
pub struct Run {
    pub id: i64,
    pub evidence: Evidence,
    pub cached: bool,
}

#[derive(Clone, Copy)]
pub enum Priority {
    Interactive,
    Background,
}

struct Ticket {
    request: Request,
    cancel: CancellationToken,
    reply: oneshot::Sender<Result<Run, Error>>,
}

#[derive(Clone)]
pub struct Queue {
    pinned: bool,
    interactive: mpsc::Sender<Ticket>,
    background: mpsc::Sender<Ticket>,
    threads: u32,
    hash_mib: u32,
}

impl Queue {
    /// Multi-search comparisons require a stable installation across tickets.
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    /// Pin the trusted selection until the user explicitly replaces it.
    pub async fn pinned(
        installation: Installation,
        cache: impl Cache,
        threads: u32,
        hash_mib: u32,
    ) -> Result<Self, Error> {
        let identity = installation.identity().await?;
        Self::create(installation, cache, threads, hash_mib, Some(identity))
    }

    /// Share clones of one queue across all callers in the desktop process.
    pub fn start(
        installation: Installation,
        cache: impl Cache,
        threads: u32,
        hash_mib: u32,
    ) -> Result<Self, Error> {
        Self::create(installation, cache, threads, hash_mib, None)
    }

    fn create(
        installation: Installation,
        cache: impl Cache,
        threads: u32,
        hash_mib: u32,
        pin: Option<Vec<[u8; 32]>>,
    ) -> Result<Self, Error> {
        Settings {
            threads,
            hash_mib,
            multipv: 1,
        }
        .validate()?;
        if installation.networks.len() > 2 {
            return Err(Error::Limits);
        }
        let (interactive, foreground) = mpsc::channel(16);
        let (background, backlog) = mpsc::channel(16);
        let pinned = pin.is_some();
        tokio::spawn(dispatch((installation, pin), cache, foreground, backlog));
        Ok(Self {
            pinned,
            interactive,
            background,
            threads,
            hash_mib,
        })
    }

    pub async fn submit(
        &self,
        priority: Priority,
        request: Request,
        cancel: &CancellationToken,
    ) -> Result<Run, Error> {
        let settings = request.settings;
        settings.validate()?;
        if settings.threads > self.threads || settings.hash_mib > self.hash_mib {
            return Err(Error::Limits);
        }
        validate(&request)?;
        let sender = match priority {
            Priority::Interactive => &self.interactive,
            Priority::Background => &self.background,
        };
        let (reply, result) = oneshot::channel();
        let cancel = cancel.child_token();
        let _guard = cancel.clone().drop_guard();
        sender
            .try_send(Ticket {
                request,
                cancel,
                reply,
            })
            .map_err(|err| match err {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Cleanup,
            })?;
        result.await.map_err(|_| Error::Cleanup)?
    }
}

fn validate(request: &Request) -> Result<(), Error> {
    let candidates: Vec<_> = request.candidates.iter().map(String::as_str).collect();
    Job::new(
        &request.line,
        request.nodes,
        &candidates,
        request.settings.multipv,
    )?;
    Ok(())
}

async fn next_interactive(queue: &mut mpsc::Receiver<Ticket>) -> Option<Ticket> {
    while let Some(ticket) = queue.recv().await {
        if !ticket.cancel.is_cancelled() {
            return Some(ticket);
        }
        let _ = ticket.reply.send(Err(Error::Cancelled));
    }
    None
}

type Selected = (Installation, Option<Vec<[u8; 32]>>);

async fn dispatch(
    installation: Selected,
    cache: impl Cache,
    mut foreground: mpsc::Receiver<Ticket>,
    mut backlog: mpsc::Receiver<Ticket>,
) {
    loop {
        let ticket = tokio::select! {
            biased;
            Some(ticket) = foreground.recv() => ticket,
            Some(background) = backlog.recv() => {
                let cancel = background.cancel.clone();
                let running = execute(&installation, &cache, background);
                tokio::pin!(running);
                tokio::select! {
                    result = &mut running => {
                        if result.is_err() { return; }
                        continue;
                    }
                    Some(ticket) = next_interactive(&mut foreground) => {
                        cancel.cancel();
                        if running.await.is_err() { return; }
                        ticket
                    }
                }
            }
            else => return,
        };
        if execute(&installation, &cache, ticket).await.is_err() {
            return;
        }
    }
}

async fn execute(installation: &Selected, cache: &impl Cache, ticket: Ticket) -> Result<(), ()> {
    let result = analyze(installation, cache, &ticket.request, &ticket.cancel).await;
    let failed_cleanup = matches!(result, Err(Error::Cleanup));
    let _ = ticket.reply.send(result);
    if failed_cleanup { Err(()) } else { Ok(()) }
}

fn check(cancel: &CancellationToken) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

async fn analyze(
    (installation, pin): &Selected,
    cache: &impl Cache,
    request: &Request,
    cancel: &CancellationToken,
) -> Result<Run, Error> {
    check(cancel)?;
    let files = installation.identity().await?;
    if pin.as_ref().is_some_and(|expected| *expected != files) {
        return Err(Error::Executable);
    }
    let candidates: Vec<_> = request.candidates.iter().map(String::as_str).collect();
    let settings = request.settings;
    let job = Job::new(&request.line, request.nodes, &candidates, settings.multipv)?;
    let key = serde_json::to_string(&(
        "stockfish-exact-v2",
        "standard-v1",
        &files,
        settings,
        &job.commands,
    ))
    .map_err(|_| Error::Storage)?;
    check(cancel)?;
    if !request.refresh
        && let Some((id, value)) = cache.latest(&key).await?
        && let Ok(evidence) = serde_json::from_str::<Evidence>(&value)
        && evidence.engine.settings == settings
        && (1..=2).contains(&evidence.engine.attempts)
        && evidence.engine.name.split_whitespace().next() == Some("Stockfish")
        && job.accepts(&evidence)
    {
        check(cancel)?;
        return Ok(Run {
            id,
            evidence,
            cached: true,
        });
    }
    let evidence = search(
        &installation.executable,
        settings,
        &request.line,
        request.nodes,
        &candidates,
        cancel,
    )
    .await?;
    if installation.identity().await? != files {
        return Err(Error::Executable);
    }
    check(cancel)?;
    let value = serde_json::to_string(&evidence).map_err(|_| Error::Storage)?;
    let id = cache.append(Completed { key, value }).await?;
    Ok(Run {
        id,
        evidence,
        cached: false,
    })
}
