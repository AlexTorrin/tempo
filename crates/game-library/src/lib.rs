//! Bounded local imports and library ports. Source text and annotations are untrusted data.
mod browse;
mod export;
mod input;
mod online;
mod replay;
mod storage;
mod temporary;
mod workspace;

pub use browse::{
    Collection, Entry, InvalidSearch, KindFilter, LibraryReader, MAX_COLLECTIONS, PAGE_SIZE, Page,
    Search,
};
pub use export::{ExportNode, export_pgn, restore_line_comments};
pub use online::{OnlineError, OnlineGame, OnlineStore, Perspective, Platform};
pub use storage::{Decision, Format, Identity, Import, LibraryStore, Saved};
pub use temporary::{
    TemporaryAction, TemporaryBoard, TemporaryError, TemporaryStep, TemporaryView,
};
pub use workspace::{
    BoardAction, BoardNotice, BoardPosition, BoardState, BoardStep, BoardView, Hypothesis, NodeRef,
    WorkspaceStore,
};

use chess_core::{ChessError, MoveNotation, PositionSnapshot};
use std::collections::BTreeMap;

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_GAMES: usize = 1024;
pub const MAX_DEPTH: usize = 32;
pub const MAX_NODES: usize = 50_000;

#[derive(Debug, PartialEq, Eq)]
pub enum BatchError {
    TooLarge,
    TooManyGames,
    Empty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Tags,
    InvalidToken,
    Variation,
    Result,
    Empty,
    DepthLimit,
    NodeLimit,
    Chess(ChessError),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic<'a> {
    pub file: &'a str,
    pub game: usize,
    /// One-based relative to the supplied root; zero denotes a header error.
    pub ply: usize,
    pub problem: Problem,
}

#[derive(Debug)]
pub struct Batch<'a> {
    pub source: &'a str,
    pub records: Vec<Record<'a>>,
}

#[derive(Debug)]
pub struct Record<'a> {
    pub raw: &'a str,
    pub parsed: Result<Game, Diagnostic<'a>>,
}

#[derive(Debug)]
pub struct Game {
    pub tags: BTreeMap<String, String>,
    /// Index zero is the root. Indices are local to this import.
    pub nodes: Vec<Node>,
    pub result: String,
}

#[derive(Debug)]
pub struct Node {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub ply: usize,
    pub played: Option<MoveNotation>,
    pub position: PositionSnapshot,
    pub comments: Vec<String>,
    pub nags: Vec<u8>,
}

/// File is a diagnostic label only. No path is opened.
pub fn parse_pgn<'a>(file: &'a str, source: &'a str) -> Result<Batch<'a>, BatchError> {
    if source.len() > MAX_BYTES {
        return Err(BatchError::TooLarge);
    }
    let frames = input::frames(source)?;
    let mut remaining = MAX_NODES;
    let records = frames
        .into_iter()
        .enumerate()
        .map(|(index, raw)| {
            let parsed = replay::parse(raw, &mut remaining).map_err(|(ply, problem)| Diagnostic {
                file,
                game: index + 1,
                ply,
                problem,
            });
            Record { raw, parsed }
        })
        .collect();
    Ok(Batch { source, records })
}
