use crate::{BatchError, Format, Identity, Import, Problem, Record};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform {
    Lichess,
    ChessCom,
}

impl Platform {
    /// Estimated duration per player, using each site's rapid boundaries.
    pub fn rapid(self, control: &str) -> Option<bool> {
        let (base, increment) = control.split_once('+').unwrap_or((control, "0"));
        let seconds = |s: &str| {
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse::<u32>().ok()
        };
        if control == "-"
            || control
                .strip_prefix("1/")
                .and_then(seconds)
                .is_some_and(|s| s >= 86400)
        {
            return Some(false);
        }
        let range = match self {
            Self::Lichess => 480..1500,
            Self::ChessCom => 600..86400,
        };
        let duration = seconds(base)?.checked_add(seconds(increment)?.checked_mul(40)?)?;
        (duration > 0).then(|| range.contains(&duration))
    }

    pub fn start_utc(date: &str, clock: &str) -> Option<i64> {
        use time::{PrimitiveDateTime, macros::format_description};
        let format = format_description!("[year].[month].[day] [hour]:[minute]:[second]");
        let timestamp = PrimitiveDateTime::parse(&format!("{date} {clock}"), format)
            .ok()?
            .assume_utc()
            .unix_timestamp();
        (timestamp > 0).then_some(timestamp)
    }

    pub fn valid_username(self, username: &str) -> bool {
        identifier(username)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Lichess => "lichess",
            Self::ChessCom => "chess.com",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum OnlineError {
    InvalidIdentifier,
    Batch(BatchError),
    MultipleGames,
    InvalidGame { ply: usize, problem: Problem },
    Unfinished,
    InvalidPlayers,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Perspective {
    pub username: String,
    pub is_white: bool,
}

pub struct OnlineGame<'a> {
    platform: Platform,
    external: &'a str,
    perspective: Perspective,
    import: Import<'a>,
    identity: Identity,
}

fn identifier(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl<'a> OnlineGame<'a> {
    pub fn prepare(
        platform: Platform,
        username: &str,
        external: &'a str,
        pgn: &'a str,
    ) -> Result<Self, OnlineError> {
        if !platform.valid_username(username) || !identifier(external) {
            return Err(OnlineError::InvalidIdentifier);
        }
        let import = Import::prepare(Format::Pgn, external, pgn).map_err(OnlineError::Batch)?;
        let [record] = import.batch().records.as_slice() else {
            return Err(OnlineError::MultipleGames);
        };
        let game = record
            .parsed
            .as_ref()
            .map_err(|e| OnlineError::InvalidGame {
                ply: e.ply,
                problem: e.problem.clone(),
            })?;
        let identity = Identity::of(game);
        if identity.moves.is_empty() || identity.result == "*" {
            return Err(OnlineError::Unfinished);
        }
        let is_white = identity.white.eq_ignore_ascii_case(username);
        if identity.white.is_empty()
            || identity.black.is_empty()
            || is_white == identity.black.eq_ignore_ascii_case(username)
        {
            return Err(OnlineError::InvalidPlayers);
        }
        Ok(Self {
            platform,
            external,
            identity,
            import,
            perspective: Perspective {
                username: username.into(),
                is_white,
            },
        })
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }
    pub fn external(&self) -> &str {
        self.external
    }
    pub fn perspective(&self) -> &Perspective {
        &self.perspective
    }
    pub fn identity(&self) -> &Identity {
        &self.identity
    }
    pub fn record(&self) -> &Record<'a> {
        &self.import.batch().records[0]
    }
}

pub trait OnlineStore {
    type Error;
    /// Returns the durable library ID, or None for conflicting external identity.
    fn save_online(
        &self,
        game: &OnlineGame<'_>,
    ) -> impl Future<Output = Result<Option<i64>, Self::Error>> + Send;
    fn perspectives(
        &self,
        game: i64,
    ) -> impl Future<Output = Result<Vec<Perspective>, Self::Error>> + Send;
}
