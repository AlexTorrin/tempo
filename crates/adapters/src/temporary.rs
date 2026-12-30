use crate::{Library, Summary};
use game_library::{
    BoardAction, BoardNotice, Format, Import, Saved, TemporaryAction, TemporaryBoard,
    TemporaryError,
};

#[derive(Default, Clone)]
pub(crate) struct Session {
    pub board: TemporaryBoard,
    pub revision: Option<i64>,
}

impl Session {
    pub fn at(&self, revision: i64, black: bool) -> Self {
        if self.revision == Some(revision) {
            return self.clone();
        }
        let mut next = Self::default();
        if black {
            next.board
                .apply(0, TemporaryAction::Flip)
                .expect("fresh board");
        }
        next
    }

    pub fn apply(&mut self, action: BoardAction) -> BoardNotice {
        let action = match action {
            BoardAction::SelectTemporary(node) => TemporaryAction::Select(node),
            BoardAction::Play(uci) => TemporaryAction::Play(uci),
            BoardAction::Back => TemporaryAction::Back,
            BoardAction::Forward => TemporaryAction::Forward,
            BoardAction::First => TemporaryAction::First,
            BoardAction::Flip => TemporaryAction::Flip,
            _ => return BoardNotice::Missing,
        };
        match self.board.apply(self.board.revision(), action) {
            Ok(_) => BoardNotice::Ready,
            Err(error) => match error {
                TemporaryError::Conflict => BoardNotice::Conflict,
                TemporaryError::Illegal => BoardNotice::Illegal,
                TemporaryError::Missing | TemporaryError::Empty => BoardNotice::Missing,
                TemporaryError::Limit => BoardNotice::Limit,
            },
        }
    }
}

pub enum TemporarySave {
    Saved { summary: Summary, saved: Saved },
    Conflict { summary: Summary },
    Invalid(TemporaryError),
}

impl Library {
    /// Save the currently acknowledged default board under both database guards.
    /// The session lock prevents concurrent local moves; the SQL transaction
    /// rejects source navigation or restore from other callers/pools.
    pub async fn save_current_temporary(
        &self,
        board_revision: i64,
        library_revision: i64,
    ) -> Result<TemporarySave, sqlx::Error> {
        let session = self.2.lock().await;
        if session.revision != Some(board_revision) {
            return Ok(TemporarySave::Invalid(TemporaryError::Conflict));
        }
        let pgn = match session.board.pgn(session.board.revision()) {
            Ok(pgn) => pgn,
            Err(error) => return Ok(TemporarySave::Invalid(error)),
        };
        let import =
            Import::prepare(Format::Pgn, "Tempo temporary board", &pgn).map_err(|_| invalid())?;
        let (summary, mut rows) = self
            .save_guarded(&import, Some(library_revision), Some(board_revision))
            .await?;
        Ok(match rows.pop() {
            Some(saved) => TemporarySave::Saved { summary, saved },
            None => TemporarySave::Conflict { summary },
        })
    }

    /// Explicit user save only. The host must hold its session's board lock
    /// across this call. No move, cursor or orientation write occurs here.
    /// A failed transaction leaves both the library and borrowed board intact.
    pub async fn save_temporary(
        &self,
        board: &TemporaryBoard,
        board_revision: i64,
        library_revision: i64,
    ) -> Result<TemporarySave, sqlx::Error> {
        let pgn = match board.pgn(board_revision) {
            Ok(pgn) => pgn,
            Err(error) => return Ok(TemporarySave::Invalid(error)),
        };
        let import =
            Import::prepare(Format::Pgn, "Tempo temporary board", &pgn).map_err(|_| invalid())?;
        if import.batch().records.len() != 1 || import.batch().records[0].parsed.is_err() {
            return Err(invalid());
        }
        let (summary, mut rows) = self.save_at(&import, Some(library_revision)).await?;
        match rows.pop() {
            Some(saved) => Ok(TemporarySave::Saved { summary, saved }),
            None => Ok(TemporarySave::Conflict { summary }),
        }
    }
}

fn invalid() -> sqlx::Error {
    sqlx::Error::Protocol("Temporary board export failed replay validation".into())
}
