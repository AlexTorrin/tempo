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
    compatibility: String,
    pub id: i64,
    pub evidence: Evidence,
    pub cached: bool,
}

impl Run {
    pub fn compatibility(&self) -> &str {
        &self.compatibility
    }
}

/// Revalidate ordered, integrity-checked cache rows against the requests
/// of one comparison, without needing the original executable on disk.
pub struct Replay {
    files: Vec<[u8; 32]>,
    settings: Settings,
    rows: std::vec::IntoIter<(i64, String, String)>,
}

type Compatibility<'a> = (&'a str, &'a str, Vec<[u8; 32]>, Settings, String);

impl Replay {
    pub fn new(rows: Vec<(i64, String, String)>) -> Result<Self, Error> {
        let (_, key, _) = rows.first().ok_or(Error::Incomplete)?;
        let (_, _, files, settings, _): Compatibility =
            serde_json::from_str(key).map_err(|_| Error::Storage)?;
        settings.validate()?;
        if !(1..=3).contains(&files.len()) {
            return Err(Error::Storage);
        }
        Ok(Self {
            files,
            settings,
            rows: rows.into_iter(),
        })
    }

    pub fn next_run(&mut self, request: Request) -> Result<Run, Error> {
        let (id, key, value) = self.rows.next().ok_or(Error::Incomplete)?;
        let candidates: Vec<_> = request.candidates.iter().map(String::as_str).collect();
        let job = Job::new(
            &request.line,
            request.nodes,
            &candidates,
            self.settings.multipv,
        )?;
        if key != compatibility(&self.files, self.settings, &job)? {
            return Err(Error::Storage);
        }
        let evidence = decode(&value, self.settings, &job).ok_or(Error::Storage)?;
        Ok(Run {
            id,
            compatibility: key,
            evidence,
            cached: true,
        })
    }

    pub fn finished(&self) -> bool {
        self.rows.len() == 0
    }
}

#[derive(Clone, Copy)]
pub enum Priority {
    Interactive,
    Background,
}

struct Ticket {
    request: Request,
    cancel: CancellationToken,
    transient: bool,
    reply: oneshot::Sender<Result<Output, Error>>,
}

enum Output {
    Stored(Run),
    Transient(Evidence),
}

#[derive(Clone)]
pub struct Queue {
    pin: Option<Vec<[u8; 32]>>,
    interactive: mpsc::Sender<Ticket>,
    background: mpsc::Sender<Ticket>,
    threads: u32,
    hash_mib: u32,
}

impl Queue {
    /// Identity captured at selection for an embedded-weights installation.
    pub fn pinned_executable(&self) -> Option<[u8; 32]> {
        match self.pin.as_deref()? {
            [digest] => Some(*digest),
            _ => None,
        }
    }

    /// Multi-search comparisons require a stable installation across tickets.
    pub fn is_pinned(&self) -> bool {
        self.pin.is_some()
    }

    /// A completed comparison may satisfy another pass only on the same build.
    pub fn matches_run(&self, run: &Run, settings: Settings) -> bool {
        let Some(pin) = &self.pin else {
            return false;
        };
        let Ok((_, _, files, stored, _)) =
            serde_json::from_str::<Compatibility>(&run.compatibility)
        else {
            return false;
        };
        pin == &files && settings == stored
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
        tokio::spawn(dispatch(
            (installation, pin.clone()),
            cache,
            foreground,
            backlog,
        ));
        Ok(Self {
            pin,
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
        match self.enqueue(priority, request, cancel, false).await? {
            Output::Stored(run) => Ok(run),
            Output::Transient(_) => Err(Error::Incomplete),
        }
    }

    /// Use the same pinned worker and resource limits without reading or
    /// persisting cache entries for an unsaved line.
    pub async fn evaluate_unsaved(
        &self,
        request: Request,
        cancel: &CancellationToken,
    ) -> Result<Evidence, Error> {
        match self
            .enqueue(Priority::Interactive, request, cancel, true)
            .await?
        {
            Output::Transient(evidence) => Ok(evidence),
            Output::Stored(_) => Err(Error::Incomplete),
        }
    }

    async fn enqueue(
        &self,
        priority: Priority,
        request: Request,
        cancel: &CancellationToken,
        transient: bool,
    ) -> Result<Output, Error> {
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
                transient,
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
    let result = analyze(
        installation,
        cache,
        &ticket.request,
        &ticket.cancel,
        ticket.transient,
    )
    .await;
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
    transient: bool,
) -> Result<Output, Error> {
    check(cancel)?;
    let files = installation.identity().await?;
    if pin.as_ref().is_some_and(|expected| *expected != files) {
        return Err(Error::Executable);
    }
    let candidates: Vec<_> = request.candidates.iter().map(String::as_str).collect();
    let settings = request.settings;
    let job = Job::new(&request.line, request.nodes, &candidates, settings.multipv)?;
    let key = compatibility(&files, settings, &job)?;
    check(cancel)?;
    if !transient
        && !request.refresh
        && let Some((id, value)) = cache.latest(&key).await?
        && let Some(evidence) = decode(&value, settings, &job)
    {
        check(cancel)?;
        return Ok(Output::Stored(Run {
            compatibility: key,
            id,
            evidence,
            cached: true,
        }));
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
    if transient {
        return Ok(Output::Transient(evidence));
    }
    let value = serde_json::to_string(&evidence).map_err(|_| Error::Storage)?;
    let id = cache
        .append(Completed {
            key: key.clone(),
            value,
        })
        .await?;
    Ok(Output::Stored(Run {
        compatibility: key,
        id,
        evidence,
        cached: false,
    }))
}

fn compatibility(files: &[[u8; 32]], settings: Settings, job: &Job<'_>) -> Result<String, Error> {
    serde_json::to_string(&(
        "stockfish-exact-v2",
        "standard-v1",
        files,
        settings,
        &job.commands,
    ))
    .map_err(|_| Error::Storage)
}

fn decode(value: &str, settings: Settings, job: &Job<'_>) -> Option<Evidence> {
    let evidence: Evidence = serde_json::from_str(value).ok()?;
    (evidence.engine.settings == settings
        && (1..=2).contains(&evidence.engine.attempts)
        && evidence.engine.name.split_whitespace().next() == Some("Stockfish")
        && job.accepts(&evidence))
    .then_some(evidence)
}
