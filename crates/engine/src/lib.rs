//! Supervised Stockfish processes. A successful probe is capability data only.
#![forbid(unsafe_code)]

mod queue;
mod search;
pub use queue::{Cache, Completed, Installation, Priority, Queue, Replay, Request, Run};
use search::Job;
pub use search::{Evidence, Iteration, Score, Variation, Wdl, search};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdout, Command},
    time::timeout,
};
pub use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub threads: u32,
    pub hash_mib: u32,
    pub multipv: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            threads: 1,
            hash_mib: 16,
            multipv: 1,
        }
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Probe {
    pub name: String,
    pub show_wdl: bool,
    pub settings: Settings,
    pub attempts: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Busy,
    Storage,
    Executable,
    Limits,
    Unsupported,
    Protocol,
    Exit,
    Timeout,
    Cleanup,
    Terminal,
    Candidates,
    Cancelled,
    Incomplete,
}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Exit
    }
}

/// Run a trusted executable selected by the user. Requires a Tokio runtime
/// with I/O and time enabled. Path checks cannot establish binary provenance.
pub async fn probe(path: &Path, settings: Settings) -> Result<Probe, Error> {
    supervise(path, settings, Duration::from_secs(5)).await
}

async fn supervise(path: &Path, settings: Settings, deadline: Duration) -> Result<Probe, Error> {
    run(path, settings, deadline, None, &CancellationToken::new())
        .await
        .map(|(probe, _)| probe)
}

async fn run(
    path: &Path,
    settings: Settings,
    deadline: Duration,
    job: Option<&Job<'_>>,
    cancel: &CancellationToken,
) -> Result<(Probe, Option<Iteration>), Error> {
    settings.validate()?;
    if !path.is_absolute() || !path.is_file() {
        return Err(Error::Executable);
    }
    let path = path.canonicalize().map_err(|_| Error::Executable)?;
    for attempts in 1..=2 {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut child = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| Error::Executable)?;
        let result = exchange(&mut child, settings, deadline, job, cancel).await;
        if result.is_err() && child.id().is_some() {
            child.kill().await.map_err(|_| Error::Cleanup)?;
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        match result {
            Err(Error::Exit | Error::Timeout) if attempts == 1 => continue,
            other => {
                return other.map(|(name, show_wdl, iteration)| {
                    (
                        Probe {
                            name,
                            show_wdl,
                            settings,
                            attempts,
                        },
                        iteration,
                    )
                });
            }
        }
    }
    unreachable!("second attempt always returns")
}

impl Settings {
    fn validate(self) -> Result<(), Error> {
        if !(1..=16).contains(&self.threads)
            || !(1..=512).contains(&self.hash_mib)
            || !(1..=8).contains(&self.multipv)
        {
            return Err(Error::Limits);
        }
        Ok(())
    }
}

async fn exchange(
    child: &mut Child,
    settings: Settings,
    deadline: Duration,
    job: Option<&Job<'_>>,
    cancel: &CancellationToken,
) -> Result<(String, bool, Option<Iteration>), Error> {
    let mut input = child.stdin.take().ok_or(Error::Exit)?;
    let mut output = BufReader::new(child.stdout.take().ok_or(Error::Exit)?);
    let started = tokio::time::Instant::now();
    let startup = async {
        let identity = handshake(&mut input, &mut output, settings).await?;
        if !output.buffer().is_empty() {
            return Err(Error::Protocol);
        }
        if let Some(job) = job {
            input.write_all(job.commands.as_bytes()).await?;
        }
        Ok::<_, Error>(identity)
    };
    let (name, show_wdl) = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(Error::Cancelled),
        result = timeout(deadline, startup) => result.map_err(|_| Error::Timeout)??,
    };
    let iteration = if let Some(job) = job {
        let iteration = job.collect(child, &mut input, &mut output, cancel).await?;
        if !iteration.matches_wdl(show_wdl) {
            return Err(Error::Protocol);
        }
        Some(iteration)
    } else {
        None
    };
    let shutdown = if job.is_some() {
        deadline
    } else {
        deadline.saturating_sub(started.elapsed())
    };
    timeout(shutdown, async {
        input.write_all(b"quit\n").await?;
        drop(input);
        if !output.fill_buf().await?.is_empty() {
            return Err(Error::Protocol);
        }
        if !child.wait().await?.success() {
            return Err(Error::Exit);
        }
        Ok((name, show_wdl, iteration))
    })
    .await
    .map_err(|_| Error::Timeout)?
}

async fn handshake(
    input: &mut tokio::process::ChildStdin,
    output: &mut BufReader<ChildStdout>,
    settings: Settings,
) -> Result<(String, bool), Error> {
    let mut remaining = 512;
    input.write_all(b"uci\n").await?;
    let mut hello = Hello::default();
    loop {
        let line = next_line(output, &mut remaining).await?;
        if line == "uciok" {
            break;
        }
        hello.parse(&line)?;
    }
    let name = hello.name.ok_or(Error::Unsupported)?;
    for ((key, value), range) in OPTIONS
        .into_iter()
        .zip([settings.threads, settings.hash_mib, settings.multipv])
        .zip(hello.ranges)
    {
        let (min, max) = range.ok_or(Error::Unsupported)?;
        if !(min..=max).contains(&value) {
            return Err(Error::Unsupported);
        }
        input
            .write_all(format!("setoption name {key} value {value}\n").as_bytes())
            .await?;
    }
    if hello.show_wdl {
        input
            .write_all(b"setoption name UCI_ShowWDL value true\n")
            .await?;
    }
    input.write_all(b"isready\n").await?;
    loop {
        let line = next_line(output, &mut remaining).await?;
        if line == "readyok" {
            break;
        }
        if !line.starts_with("info string ") && !line.is_empty() {
            return Err(Error::Protocol);
        }
    }
    Ok((name, hello.show_wdl))
}

async fn next_line(
    output: &mut BufReader<ChildStdout>,
    remaining: &mut usize,
) -> Result<String, Error> {
    *remaining = remaining.checked_sub(1).ok_or(Error::Protocol)?;
    let mut bytes = Vec::new();
    output.take(8193).read_until(b'\n', &mut bytes).await?;
    if bytes.is_empty() {
        return Err(Error::Exit);
    }
    if bytes.len() > 8192 || !bytes.ends_with(b"\n") {
        return Err(Error::Protocol);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::Protocol)?;
    Ok(text.trim().to_owned())
}

const OPTIONS: [&str; 3] = ["Threads", "Hash", "MultiPV"];

#[derive(Default)]
struct Hello {
    name: Option<String>,
    show_wdl: bool,
    ranges: [Option<(u32, u32)>; 3],
}

impl Hello {
    fn parse(&mut self, line: &str) -> Result<(), Error> {
        if let Some(name) = line.strip_prefix("id name ") {
            if name.split_whitespace().next() != Some("Stockfish")
                || name.chars().any(char::is_control)
            {
                return Err(Error::Unsupported);
            }
            if self.name.replace(name.to_owned()).is_some() {
                return Err(Error::Protocol);
            }
        } else if let Some(option) = line.strip_prefix("option name ") {
            self.option(option)?;
        } else if line == "readyok"
            || line.starts_with("bestmove")
            || line.starts_with("info depth")
        {
            return Err(Error::Protocol);
        }
        Ok(())
    }

    fn option(&mut self, option: &str) -> Result<(), Error> {
        let Some((key, definition)) = option.split_once(" type ") else {
            return Err(Error::Protocol);
        };
        if key == "UCI_ShowWDL" {
            if self.show_wdl || !matches!(definition, "check default false" | "check default true")
            {
                return Err(Error::Protocol);
            }
            self.show_wdl = true;
            return Ok(());
        }
        let Some(index) = OPTIONS.iter().position(|&k| k == key) else {
            return Ok(());
        };
        let tokens: Vec<_> = definition.split_whitespace().collect();
        let ["spin", "default", default, "min", min, "max", max] = tokens.as_slice() else {
            return Err(Error::Protocol);
        };
        let number = |s: &str| s.parse::<u32>().map_err(|_| Error::Protocol);
        let (min, max) = (number(min)?, number(max)?);
        if !(min..=max).contains(&number(default)?)
            || self.ranges[index].replace((min, max)).is_some()
        {
            return Err(Error::Protocol);
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests;
