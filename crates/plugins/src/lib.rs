//! Compiled coach tools. Only the trusted host constructs a session registry.
use chess_core::PositionSnapshot;
use schemars::{JsonSchema, schema::RootSchema, schema_for};
use serde::{Deserialize, Serialize};
use std::{num::NonZeroU64, time::Duration};
use tokio_util::sync::CancellationToken;
mod games;
mod preview;
pub use games::{GameTools, Loss, Open, Selection};
pub use preview::{Frame, LineId, LineReader, Overlay, Pending};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    ReadBoard,
    SearchGames,
    OpenBoard,
    AnnotateBoard,
    PlayBoard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tool {
    BoardSnapshot,
    GamesSearch,
    BoardOpen,
    BoardAnnotate,
    BoardPlay,
}

pub struct Manifest {
    pub id: &'static str,
    pub version: u16,
    pub capability: Capability,
    pub input: RootSchema,
    pub output: RootSchema,
    pub timeout: Duration,
    pub read_only: bool,
    pub max_retries: u8,
}

impl Tool {
    fn manifest(self) -> Manifest {
        match self {
            Self::BoardAnnotate | Self::BoardPlay => preview::manifest(self),
            Self::GamesSearch => Manifest {
                id: "games.search",
                version: 1,
                capability: Capability::SearchGames,
                input: schema_for!(games::Search),
                output: schema_for!(Option<Loss>),
                timeout: Duration::from_secs(3),
                read_only: true,
                max_retries: 0,
            },
            Self::BoardOpen => Manifest {
                id: "board.open",
                version: 1,
                capability: Capability::OpenBoard,
                input: schema_for!(Open),
                output: schema_for!(Snapshot),
                timeout: Duration::from_secs(3),
                read_only: false,
                max_retries: 0,
            },
            Self::BoardSnapshot => Manifest {
                id: "board.snapshot",
                version: 1,
                capability: Capability::ReadBoard,
                input: schema_for!(SnapshotRequest),
                output: schema_for!(Snapshot),
                timeout: Duration::from_secs(3),
                read_only: true,
                max_retries: 0,
            },
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SnapshotRequest {
    #[schemars(range(min = 0))]
    revision: i64,
}

#[derive(Clone, Debug, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Node {
    Source(i64),
    Hypothesis(i64),
}

#[derive(Clone, Debug, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub revision: i64,
    pub game_id: i64,
    pub record_id: i64,
    pub node: Node,
    pub fen: String,
}

impl Snapshot {
    fn validate(self, expected: i64) -> Result<Self, Error> {
        if self.revision != expected {
            return Err(Error::Stale);
        }
        let (Node::Source(id) | Node::Hypothesis(id)) = self.node;
        if self.game_id <= 0
            || self.record_id <= 0
            || id <= 0
            || !PositionSnapshot::from_fen(&self.fen).is_ok_and(|p| p.fen() == self.fen)
        {
            return Err(Error::InvalidResponse);
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Duplicate,
    UnsupportedVersion,
    UnknownTool,
    Denied,
    InvalidArguments,
    InvalidResponse,
    Stale,
    NoBoard,
    AmbiguousScope,
    IncompleteMetadata,
    MissingSource,
    Unavailable,
    Cancelled,
    Timeout,
}

pub trait BoardReader {
    fn snapshot(&self, revision: i64) -> impl Future<Output = Result<Snapshot, Error>> + Send;
}

pub struct Call<'a> {
    pub session: NonZeroU64,
    pub id: &'a str,
    pub version: u16,
    pub arguments: &'a str,
}

pub struct Registry {
    session: NonZeroU64,
    preview: preview::Preview,
    entries: Vec<(Tool, Manifest)>,
}

impl Registry {
    pub fn new(
        session: NonZeroU64,
        tools: &[(Tool, u16)],
        grants: &[Capability],
    ) -> Result<Self, Error> {
        let mut registry = Self {
            session,
            preview: Default::default(),
            entries: Vec::new(),
        };
        for &(tool, version) in tools {
            let manifest = tool.manifest();
            if version != manifest.version {
                return Err(Error::UnsupportedVersion);
            }
            if !grants.contains(&manifest.capability) {
                return Err(Error::Denied);
            }
            if registry.manifests().any(|m| m.id == manifest.id) {
                return Err(Error::Duplicate);
            }
            registry.entries.push((tool, manifest));
        }
        Ok(registry)
    }

    pub fn manifests(&self) -> impl Iterator<Item = &Manifest> {
        self.entries.iter().map(|(_, manifest)| manifest)
    }

    fn authorize(&self, call: &Call<'_>, expected: Tool) -> Result<Duration, Error> {
        if call.session != self.session {
            return Err(Error::Denied);
        }
        let (tool, manifest) = self
            .entries
            .iter()
            .find(|(_, m)| m.id == call.id)
            .ok_or(Error::UnknownTool)?;
        if call.version != manifest.version {
            return Err(Error::UnsupportedVersion);
        }
        if *tool != expected {
            return Err(Error::UnknownTool);
        }
        Ok(manifest.timeout)
    }

    /// `revision` comes from the host's turn context, independent of tool arguments.
    pub async fn dispatch(
        &self,
        call: Call<'_>,
        revision: i64,
        board: &impl BoardReader,
        stop: &CancellationToken,
    ) -> Result<Snapshot, Error> {
        let timeout = self.authorize(&call, Tool::BoardSnapshot)?;
        check_request(call.arguments, revision)?;
        tokio::select! {
            biased;
            _ = stop.cancelled() => Err(Error::Cancelled),
            _ = tokio::time::sleep(timeout) => Err(Error::Timeout),
            result = board.snapshot(revision) => result?.validate(revision),
        }
    }
}

fn parse<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, Error> {
    if raw.len() > 256 || !raw.trim_start().starts_with('{') {
        return Err(Error::InvalidArguments);
    }
    serde_json::from_str(raw).map_err(|_| Error::InvalidArguments)
}

fn check_request(raw: &str, revision: i64) -> Result<(), Error> {
    let request: SnapshotRequest = parse(raw)?;
    if request.revision < 0 {
        return Err(Error::InvalidArguments);
    }
    if request.revision != revision {
        return Err(Error::Stale);
    }
    Ok(())
}
