use super::{CancellationToken, Error, Probe, Settings, next_line, run};
use chess_core::{GameLine, PositionSnapshot};
use std::{path::Path, time::Duration};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout},
    time::timeout,
};

/// Signed from the side to move at the search root. Mate distance is in moves.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Score {
    Centipawns(i32),
    Mate(i32),
}

/// Stockfish win, draw and loss counts per thousand for the root mover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "[u16; 3]")]
pub struct Wdl([u16; 3]);

impl TryFrom<[u16; 3]> for Wdl {
    type Error = &'static str;

    fn try_from(counts: [u16; 3]) -> Result<Self, Self::Error> {
        if counts.into_iter().map(u32::from).sum::<u32>() != 1000 {
            return Err("invalid Stockfish WDL total");
        }
        Ok(Self(counts))
    }
}

impl Wdl {
    pub fn counts(self) -> [u16; 3] {
        self.0
    }

    /// Exact (wins + draws / 2) / 1000, scaled to 0..=10_000.
    pub fn expectation_basis_points(self) -> u16 {
        let [wins, draws, _] = self.0;
        10 * wins + 5 * draws
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Variation {
    pub score: Score,
    pub wdl: Option<Wdl>,
    pub moves: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Iteration {
    pub depth: u16,
    pub nodes: u64,
    pub lines: Vec<Variation>,
}

impl Iteration {
    pub(super) fn matches_wdl(&self, enabled: bool) -> bool {
        self.lines.iter().all(|line| line.wdl.is_some() == enabled)
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Evidence {
    pub engine: Probe,
    pub white_to_move: bool,
    pub iteration: Iteration,
}

/// Empty candidates allow all legal moves. Await cancellation for child cleanup.
pub async fn search(
    path: &Path,
    settings: Settings,
    line: &GameLine,
    nodes: u64,
    candidates: &[&str],
    cancel: &CancellationToken,
) -> Result<Evidence, Error> {
    let job = Job::new(line, nodes, candidates, settings.multipv)?;
    let (engine, iteration) =
        run(path, settings, Duration::from_secs(5), Some(&job), cancel).await?;
    Ok(Evidence {
        engine,
        white_to_move: line.current().white_to_move(),
        iteration: iteration.ok_or(Error::Incomplete)?,
    })
}

pub(super) struct Job<'a> {
    pub commands: String,
    root: &'a PositionSnapshot,
    candidates: &'a [&'a str],
    width: usize,
    pub deadline: Duration,
}

impl<'a> Job<'a> {
    pub fn new(
        line: &'a GameLine,
        nodes: u64,
        candidates: &'a [&'a str],
        multipv: u32,
    ) -> Result<Self, Error> {
        if !(1..=100_000_000).contains(&nodes) {
            return Err(Error::Limits);
        }
        if line.is_terminal() {
            return Err(Error::Terminal);
        }
        let root = line.current();
        let legal = root.legal_moves();
        if candidates.len() > legal.len()
            || candidates.iter().enumerate().any(|(i, m)| {
                candidates[..i].contains(m) || !legal.iter().any(|entry| entry.uci == *m)
            })
        {
            return Err(Error::Candidates);
        }
        let mut commands = format!("position fen {}", line.root().fen());
        let history = line.moves();
        if !history.is_empty() {
            commands.push_str(" moves");
            for entry in history {
                commands.push(' ');
                commands.push_str(&entry.uci);
            }
        }
        commands.push_str(&format!("\ngo nodes {nodes}"));
        let count = if candidates.is_empty() {
            legal.len()
        } else {
            commands.push_str(" searchmoves ");
            commands.push_str(&candidates.join(" "));
            candidates.len()
        };
        commands.push('\n');
        Ok(Self {
            commands,
            root,
            candidates,
            width: count.min(multipv as usize),
            deadline: Duration::from_secs(60),
        })
    }

    pub(super) fn accepts(&self, evidence: &Evidence) -> bool {
        let iteration = &evidence.iteration;
        if iteration.depth == 0
            || iteration.nodes == 0
            || iteration.lines.len() != self.width
            || !iteration.matches_wdl(evidence.engine.show_wdl)
            || evidence.white_to_move != self.root.white_to_move()
        {
            return false;
        }
        iteration.lines.iter().enumerate().all(|(index, pv)| {
            let Some(first) = pv.moves.first() else {
                return false;
            };
            let valid_score = match pv.score {
                Score::Centipawns(cp) => cp.unsigned_abs() <= 32_000,
                Score::Mate(m) => (1..=256).contains(&m.unsigned_abs()),
            };
            valid_score
                && (self.candidates.is_empty() || self.candidates.contains(&first.as_str()))
                && !iteration.lines[..index]
                    .iter()
                    .any(|other| other.moves.first() == Some(first))
                && replay(
                    self.root,
                    &pv.moves.iter().map(String::as_str).collect::<Vec<_>>(),
                )
                .is_ok()
        })
    }

    pub async fn collect(
        &self,
        child: &mut tokio::process::Child,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        cancel: &CancellationToken,
    ) -> Result<Iteration, Error> {
        let error = tokio::select! {
            biased;
            _ = cancel.cancelled() => Error::Cancelled,
            result = timeout(self.deadline, self.read(output)) => match result {
                Ok(result) => return result,
                Err(_) => Error::Timeout,
            }
        };
        // The interrupted reader may have consumed part of a line. Never
        // publish from this drain or reuse the process, even on clean stop.
        let _ = timeout(Duration::from_secs(1), async {
            input.write_all(b"stop\n").await?;
            let mut remaining = 4096;
            while !next_line(output, &mut remaining)
                .await?
                .starts_with("bestmove ")
            {}
            input.write_all(b"quit\n").await?;
            child.wait().await?;
            Ok::<_, Error>(())
        })
        .await;
        Err(error)
    }

    async fn read(&self, output: &mut BufReader<ChildStdout>) -> Result<Iteration, Error> {
        let mut remaining = 8192;
        let mut batch = Vec::new();
        let mut complete = None;
        loop {
            let line = next_line(output, &mut remaining).await?;
            let tokens: Vec<_> = line.split_ascii_whitespace().collect();
            match tokens.as_slice() {
                [] | ["info", "string", ..] | ["info", "depth", _, "currmove", ..] => continue,
                ["bestmove", rest @ ..] => return finish(self.root, complete, rest),
                ["info", fields @ ..] => {
                    let row = self.parse(fields)?;
                    if row.rank == 1 {
                        batch.clear();
                    }
                    if row.rank != batch.len() + 1 || row.rank > self.width {
                        return Err(Error::Protocol);
                    }
                    batch.push(row);
                    if batch.len() == self.width {
                        commit_batch(&mut batch, &mut complete)?;
                    }
                }
                _ => return Err(Error::Protocol),
            }
        }
    }

    fn parse(&self, fields: &[&str]) -> Result<Row, Error> {
        let (header, moves) = fields.split_once(|&s| s == "pv").ok_or(Error::Protocol)?;
        let Some(first) = moves.first() else {
            return Err(Error::Protocol);
        };
        if !self.candidates.is_empty() && !self.candidates.contains(first) {
            return Err(Error::Protocol);
        }
        replay(self.root, moves)?;
        let mut row = Row::default();
        let mut tokens = header.iter().copied();
        let mut score = None;
        let mut wdl = None;
        while let Some(key) = tokens.next() {
            if matches!(key, "upperbound" | "lowerbound") && score.is_some() && !row.bound {
                row.bound = true;
                continue;
            }
            let value = tokens.next().ok_or(Error::Protocol)?;
            match key {
                "depth" if row.depth == 0 => row.depth = positive(value)?,
                "multipv" if row.rank == 0 => row.rank = positive(value)?,
                "nodes" if row.nodes == 0 => row.nodes = positive(value)?,
                "wdl" if wdl.is_none() => {
                    let draw = tokens.next().ok_or(Error::Protocol)?;
                    let loss = tokens.next().ok_or(Error::Protocol)?;
                    let counts = [value, draw, loss].map(str::parse::<u16>);
                    let [Ok(w), Ok(d), Ok(l)] = counts else {
                        return Err(Error::Protocol);
                    };
                    wdl = Some(Wdl::try_from([w, d, l]).map_err(|_| Error::Protocol)?);
                }
                "score" if score.is_none() => {
                    let number = tokens
                        .next()
                        .ok_or(Error::Protocol)?
                        .parse::<i32>()
                        .map_err(|_| Error::Protocol)?;
                    score = Some(match value {
                        "cp" if number.unsigned_abs() <= 32_000 => Score::Centipawns(number),
                        "mate" if (1..=256).contains(&number.unsigned_abs()) => Score::Mate(number),
                        _ => return Err(Error::Protocol),
                    });
                }
                "seldepth" | "nps" | "hashfull" | "tbhits" | "time" => {
                    value.parse::<u64>().map_err(|_| Error::Protocol)?;
                }
                _ => return Err(Error::Protocol),
            }
        }
        if row.depth == 0 || row.nodes == 0 || row.rank == 0 {
            return Err(Error::Protocol);
        }
        row.line = Some(Variation {
            score: score.ok_or(Error::Protocol)?,
            wdl,
            moves: moves.iter().map(|s| s.to_string()).collect(),
        });
        Ok(row)
    }
}

fn positive<T: std::str::FromStr + Default + PartialEq>(value: &str) -> Result<T, Error> {
    value
        .parse()
        .ok()
        .filter(|v| *v != T::default())
        .ok_or(Error::Protocol)
}

#[derive(Default)]
struct Row {
    depth: u16,
    nodes: u64,
    rank: usize,
    bound: bool,
    line: Option<Variation>,
}

fn commit_batch(batch: &mut Vec<Row>, complete: &mut Option<Iteration>) -> Result<(), Error> {
    let depth = batch[0].depth;
    if batch.iter().any(|r| r.bound || r.depth != depth) {
        batch.clear();
        return Ok(());
    }
    if batch.windows(2).any(|pair| pair[0].nodes > pair[1].nodes) {
        return Err(Error::Protocol);
    }
    let nodes = batch.last().ok_or(Error::Protocol)?.nodes;
    if complete
        .as_ref()
        .is_some_and(|prev| depth < prev.depth || batch[0].nodes < prev.nodes)
    {
        return Err(Error::Protocol);
    }
    let mut lines: Vec<Variation> = Vec::new();
    for row in batch.drain(..) {
        let line = row.line.ok_or(Error::Protocol)?;
        if lines.iter().any(|other| other.moves[0] == line.moves[0]) {
            return Err(Error::Protocol);
        }
        lines.push(line);
    }
    *complete = Some(Iteration {
        depth,
        nodes,
        lines,
    });
    Ok(())
}

fn replay(root: &PositionSnapshot, moves: &[&str]) -> Result<(), Error> {
    if moves.len() > 256 {
        return Err(Error::Protocol);
    }
    let mut position = root.clone();
    for &m in moves {
        let (next, notation) = position.play_uci(m).map_err(|_| Error::Protocol)?;
        if notation.uci != m {
            return Err(Error::Protocol);
        }
        position = next;
    }
    Ok(())
}

fn finish(
    root: &PositionSnapshot,
    complete: Option<Iteration>,
    tokens: &[&str],
) -> Result<Iteration, Error> {
    let complete = complete.ok_or(Error::Incomplete)?;
    match tokens {
        [best] | [best, "ponder", _] if *best == complete.lines[0].moves[0] => {
            if let [_, _, reply] = tokens {
                replay(root, &[best, reply])?;
            }
            Ok(complete)
        }
        _ => Err(Error::Protocol),
    }
}
