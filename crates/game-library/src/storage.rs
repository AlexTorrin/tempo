use crate::{Batch, BatchError, Diagnostic, Game, MAX_BYTES, Problem, Record, parse_pgn, replay};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Pgn,
    Fen,
    /// Whitespace-separated SAN from the standard starting position.
    Manual,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pgn => "pgn",
            Self::Fen => "fen",
            Self::Manual => "manual",
        }
    }
}

/// Only validated domain output can be submitted to a store.
pub struct Import<'a> {
    format: Format,
    label: &'a str,
    batch: Batch<'a>,
}

impl<'a> Import<'a> {
    pub fn prepare(format: Format, label: &'a str, raw: &'a str) -> Result<Self, BatchError> {
        if label.len() > 1024 || raw.len() > MAX_BYTES {
            return Err(BatchError::TooLarge);
        }
        if raw.trim().is_empty() {
            return Err(BatchError::Empty);
        }
        let batch = if format == Format::Pgn {
            parse_pgn(label, raw)?
        } else {
            let parsed =
                replay::single(raw, format == Format::Fen).map_err(|(ply, problem)| Diagnostic {
                    file: label,
                    game: 1,
                    ply,
                    problem,
                });
            Batch {
                source: raw,
                records: vec![Record { raw, parsed }],
            }
        };
        Ok(Self {
            format,
            label,
            batch,
        })
    }

    pub fn batch(&self) -> &Batch<'a> {
        &self.batch
    }
    pub fn label(&self) -> &str {
        self.label
    }
    pub fn format(&self) -> Format {
        self.format
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Created,
    Duplicate,
    Ambiguous { candidate: i64 },
    Rejected { ply: usize, problem: Problem },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Saved {
    pub import_id: i64,
    pub game_id: Option<i64>,
    pub ordinal: usize,
    pub decision: Decision,
}

pub trait LibraryStore {
    type Error;
    fn save(
        &self,
        import: &Import<'_>,
    ) -> impl Future<Output = Result<Vec<Saved>, Self::Error>> + Send;
}

/// The first child follows the played line. Side branches and annotations
/// belong to individual source records, never to the identity key.
pub struct Identity {
    pub white: String,
    pub black: String,
    pub date: String,
    pub root: String,
    pub moves: String,
    pub result: String,
    pub context: [String; 3],
}

impl Identity {
    pub fn of(game: &Game) -> Self {
        let tag = |key: &str| {
            game.tags
                .get(key)
                .map(|s| {
                    s.split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_lowercase()
                })
                .filter(|s| s != "?")
                .unwrap_or_default()
        };
        let mut moves = Vec::new();
        let mut current = &game.nodes[0];
        while let Some(&next) = current.children.first() {
            current = &game.nodes[next];
            if let Some(played) = &current.played {
                moves.push(played.uci.as_str());
            }
        }
        Self {
            white: tag("White"),
            black: tag("Black"),
            date: tag("Date").replace('-', "."),
            root: game.nodes[0].position.fen(),
            moves: moves.join(" "),
            result: game.result.clone(),
            context: [tag("Event"), tag("Site"), tag("Round")],
        }
    }

    pub fn kind(&self) -> &'static str {
        if self.moves.is_empty() {
            "study"
        } else {
            "game"
        }
    }

    /// Exact records are handled separately. Incomplete identities or
    /// conflicting event metadata require review before combining sources.
    pub fn can_merge(&self, other: &[String; 3]) -> bool {
        !self.moves.is_empty()
            && !self.white.is_empty()
            && !self.black.is_empty()
            && self.date.len() == 10
            && self.date.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 4 | 7) {
                    b == b'.'
                } else {
                    b.is_ascii_digit()
                }
            })
            && self.result != "*"
            && &self.context == other
    }
}
