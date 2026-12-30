use crate::{Library, Summary};
use game_library::{Format, Import, Saved, TemporaryBoard, TemporaryError};

pub enum TemporarySave {
    Saved { summary: Summary, saved: Saved },
    Conflict { summary: Summary },
    Invalid(TemporaryError),
}

impl Library {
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
