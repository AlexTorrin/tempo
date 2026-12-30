use super::{BoardReader, Call, Capability, Error, Manifest, Registry, Snapshot, Tool, parse};
use chess_core::PositionSnapshot;
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub(super) fn manifest(tool: Tool) -> Manifest {
    let (id, capability, input, output) = if tool == Tool::BoardAnnotate {
        (
            "board.annotate",
            Capability::AnnotateBoard,
            schema_for!(Annotate),
            schema_for!(Overlay),
        )
    } else {
        (
            "board.play",
            Capability::PlayBoard,
            schema_for!(Play),
            schema_for!(Frame),
        )
    };
    Manifest {
        id,
        capability,
        input,
        output,
        version: 1,
        timeout: Duration::from_secs(3),
        read_only: false,
        max_retries: 0,
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineId {
    #[schemars(range(min = 1))]
    pub run_id: i64,
    #[schemars(range(min = 1))]
    pub pv: u32,
}

/// The host restricts available evidence independently of model arguments.
pub trait LineReader {
    fn resolve(
        &self,
        root: &Snapshot,
        id: LineId,
    ) -> impl Future<Output = Result<Vec<String>, Error>> + Send;
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Annotate {
    snapshot_id: i64,
    sequence: u64,
    fact_ids: [String; 0],
    line_ids: [LineId; 1],
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Play {
    snapshot_id: i64,
    sequence: u64,
    overlay_id: u64,
    line_id: LineId,
    steps: usize,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct Arrow {
    pub uci: String,
    pub san: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    pub overlay_id: u64,
    pub root: Snapshot,
    pub line_id: LineId,
    pub length: usize,
    pub arrow: Arrow,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub sequence: u64,
    pub overlay_id: u64,
    pub root: Snapshot,
    pub steps: usize,
    pub fen: String,
    pub last_move: Option<Arrow>,
}

#[derive(Default)]
pub(super) struct Preview {
    sequence: u64,
    active: Option<Active>,
}

struct Active {
    id: u64,
    root: Snapshot,
    line: LineId,
    frames: Vec<(String, Arrow)>,
}

impl Preview {
    fn next(&self, sequence: u64, revision: i64, root: &Snapshot) -> Result<u64, Error> {
        if self.sequence != sequence || revision != root.revision {
            return Err(Error::Stale);
        }
        sequence.checked_add(1).ok_or(Error::Stale)
    }
}

fn replay(root: &Snapshot, moves: Vec<String>) -> Result<Vec<(String, Arrow)>, Error> {
    if !(1..=256).contains(&moves.len()) {
        return Err(Error::InvalidResponse);
    }
    let mut position = PositionSnapshot::from_fen(&root.fen).map_err(|_| Error::InvalidResponse)?;
    let mut frames = Vec::new();
    for uci in moves {
        let (next, notation) = position
            .play_uci(&uci)
            .map_err(|_| Error::InvalidResponse)?;
        position = next;
        frames.push((
            position.fen(),
            Arrow {
                uci: notation.uci,
                san: notation.san,
            },
        ));
    }
    Ok(frames)
}

/// Keep the current preview intact while the host validates a presentation.
pub struct Pending<'a> {
    registry: &'a mut Registry,
    overlay: Overlay,
    active: Active,
}

impl Pending<'_> {
    pub fn registry(&self) -> &Registry {
        self.registry
    }
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }
    pub fn publish(self) -> Overlay {
        self.registry.preview = Preview {
            sequence: self.active.id,
            active: Some(self.active),
        };
        self.overlay
    }
}

impl Registry {
    pub fn preview_sequence(&self) -> u64 {
        self.preview.sequence
    }

    pub async fn annotate(
        &mut self,
        call: Call<'_>,
        root: &Snapshot,
        reader: &impl LineReader,
        stop: &CancellationToken,
    ) -> Result<Overlay, Error> {
        self.prepare_annotation(call, root, reader, stop)
            .await
            .map(Pending::publish)
    }

    pub async fn prepare_annotation(
        &mut self,
        call: Call<'_>,
        root: &Snapshot,
        reader: &impl LineReader,
        stop: &CancellationToken,
    ) -> Result<Pending<'_>, Error> {
        let timeout = self.authorize(&call, Tool::BoardAnnotate)?;
        let Annotate {
            snapshot_id,
            sequence,
            fact_ids: [],
            line_ids: [line],
        } = parse(call.arguments)?;
        let id = self.preview.next(sequence, snapshot_id, root)?;
        if line.run_id <= 0 || line.pv == 0 {
            return Err(Error::InvalidArguments);
        }
        let moves = tokio::select! {
            biased;
            _ = stop.cancelled() => return Err(Error::Cancelled),
            _ = tokio::time::sleep(timeout) => return Err(Error::Timeout),
            result = reader.resolve(root, line) => result?,
        };
        let frames = replay(root, moves)?;
        let overlay = Overlay {
            overlay_id: id,
            root: root.clone(),
            line_id: line,
            length: frames.len(),
            arrow: frames[0].1.clone(),
        };
        Ok(Pending {
            registry: self,
            overlay,
            active: Active {
                id,
                root: root.clone(),
                line,
                frames,
            },
        })
    }

    /// Absolute ply within the active line. Zero restores and retires the overlay.
    pub async fn play(
        &mut self,
        call: Call<'_>,
        board: &impl BoardReader,
        stop: &CancellationToken,
    ) -> Result<Frame, Error> {
        let timeout = self.authorize(&call, Tool::BoardPlay)?;
        let args: Play = parse(call.arguments)?;
        let active = self.preview.active.as_ref().ok_or(Error::Stale)?;
        let sequence = self
            .preview
            .next(args.sequence, args.snapshot_id, &active.root)?;
        if active.id != args.overlay_id || active.line != args.line_id {
            return Err(Error::Stale);
        }
        let root = tokio::select! {
            biased;
            _ = stop.cancelled() => return Err(Error::Cancelled),
            _ = tokio::time::sleep(timeout) => return Err(Error::Timeout),
            result = board.snapshot(args.snapshot_id) => result?,
        };
        if active.root != root {
            return Err(Error::Stale);
        }
        let (fen, last_move) = match args.steps {
            0 => (root.fen.clone(), None),
            n => {
                let (fen, arrow) = active.frames.get(n - 1).ok_or(Error::InvalidArguments)?;
                (fen.clone(), Some(arrow.clone()))
            }
        };
        if args.steps == 0 {
            self.preview.active = None;
        }
        self.preview.sequence = sequence;
        Ok(Frame {
            sequence,
            overlay_id: args.overlay_id,
            root,
            steps: args.steps,
            fen,
            last_move,
        })
    }
}
