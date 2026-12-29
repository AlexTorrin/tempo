use crate::board::{WorkspaceInput, WorkspaceReply};
use adapters::Library;
use game_library::{
    BatchError, Decision, Format, Import, KindFilter, Problem, Saved, Search, WorkspaceStore,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub enum InputKind {
    Pgn,
    Fen,
    Manual,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Source {
    kind: InputKind,
    label: String,
    raw: String,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct LibraryRequest {
    request: String,
    session: String,
    revision: String,
    source: Option<Source>,
    query: Option<SearchInput>,
    board: Option<WorkspaceInput>,
}

#[derive(Deserialize, TS)]
pub enum Filter {
    All,
    Games,
    Studies,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SearchInput {
    player: String,
    kind: Filter,
    result: Option<String>,
    before: Option<String>,
}

impl SearchInput {
    fn validated(&self) -> Result<Search, ()> {
        let kind = match self.kind {
            Filter::All => KindFilter::All,
            Filter::Games => KindFilter::Games,
            Filter::Studies => KindFilter::Studies,
        };
        if self.before.as_ref().is_some_and(|id| {
            id.len() > 19 || id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit())
        }) {
            return Err(());
        }
        let before = self
            .before
            .as_ref()
            .map(|id| id.parse::<i64>())
            .transpose()
            .map_err(|_| ())?;
        Search::new(&self.player, kind, self.result.clone(), before).map_err(|_| ())
    }
}

#[derive(Serialize, TS)]
pub struct GameEntry {
    id: String,
    study: bool,
    white: String,
    black: String,
    date: String,
    result: String,
    ambiguous: bool,
}

#[derive(Serialize, TS, Debug, PartialEq)]
pub enum Notice {
    Ready,
    Conflict,
    Empty,
    Size,
    Count,
}

#[derive(Serialize, TS, Debug, PartialEq)]
pub enum Outcome {
    Created,
    Duplicate,
    Ambiguous,
    Headers,
    Move,
    Token,
    Variation,
    Result,
    Limit,
    Empty,
}

#[derive(Serialize, TS)]
pub struct Row {
    ordinal: usize,
    outcome: Outcome,
    ply: Option<usize>,
}

#[derive(Serialize, TS)]
pub struct LibraryReply {
    request: String,
    session: String,
    revision: String,
    games: String,
    studies: String,
    notice: Notice,
    rows: Vec<Row>,
    entries: Vec<GameEntry>,
    next: Option<String>,
    board: WorkspaceReply,
}

fn reason(problem: Problem, ply: usize) -> Outcome {
    match problem {
        Problem::Tags => Outcome::Headers,
        Problem::Chess(_) if ply == 0 => Outcome::Headers,
        Problem::Chess(_) => Outcome::Move,
        Problem::InvalidToken => Outcome::Token,
        Problem::Variation => Outcome::Variation,
        Problem::Result => Outcome::Result,
        Problem::Empty => Outcome::Empty,
        Problem::DepthLimit | Problem::NodeLimit => Outcome::Limit,
    }
}

fn row(saved: Saved) -> Row {
    let (outcome, ply) = match saved.decision {
        Decision::Created => (Outcome::Created, None),
        Decision::Duplicate => (Outcome::Duplicate, None),
        Decision::Ambiguous { .. } => (Outcome::Ambiguous, None),
        Decision::Rejected { ply, problem } => (reason(problem, ply), Some(ply)),
    };
    Row {
        ordinal: saved.ordinal,
        outcome,
        ply,
    }
}

fn prepare(source: &Source) -> Result<Import<'_>, Notice> {
    let format = match source.kind {
        InputKind::Pgn => Format::Pgn,
        InputKind::Fen => Format::Fen,
        InputKind::Manual => Format::Manual,
    };
    Import::prepare(format, &source.label, &source.raw).map_err(|error| match error {
        BatchError::Empty => Notice::Empty,
        BatchError::TooLarge => Notice::Size,
        BatchError::TooManyGames => Notice::Count,
    })
}

pub async fn handle(db: &Library, input: LibraryRequest) -> Result<LibraryReply, ()> {
    if input.request.is_empty()
        || input.session.is_empty()
        || input.request.len() > 80
        || input.session.len() > 80
    {
        return Err(());
    }
    // Validate the read before any import can mutate the library.
    let search = input
        .query
        .as_ref()
        .map(SearchInput::validated)
        .transpose()?
        .unwrap_or_default();
    if input.source.is_some() && input.board.is_some() {
        return Err(());
    }
    let change = input
        .board
        .as_ref()
        .map(WorkspaceInput::validated)
        .transpose()?;
    let mut notice = Notice::Ready;
    let mut rows = vec![];
    match input.source.as_ref().map(prepare) {
        Some(Ok(import)) => {
            let expected = input.revision.parse::<i64>().map_err(|_| ())?;
            let (_, saved) = db.save_at(&import, Some(expected)).await.map_err(|_| ())?;
            if saved.is_empty() {
                notice = Notice::Conflict;
            }
            rows = saved.into_iter().map(row).collect();
        }
        other => {
            if let Some(Err(error)) = other {
                notice = error;
            }
        }
    }
    let (summary, page) = db.browse(&search).await.map_err(|_| ())?;
    Ok(LibraryReply {
        request: input.request,
        session: input.session,
        revision: summary.revision.to_string(),
        games: summary.games.to_string(),
        studies: summary.studies.to_string(),
        notice,
        rows,
        entries: page
            .entries
            .into_iter()
            .map(|entry| GameEntry {
                id: entry.id.to_string(),
                study: entry.study,
                white: entry.white,
                black: entry.black,
                date: entry.date,
                result: entry.result,
                ambiguous: entry.ambiguous,
            })
            .collect(),
        next: page.next.map(|id| id.to_string()),
        board: crate::board::reply(db.workspace(change).await.map_err(|_| ())?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(kind: InputKind, raw: &str, revision: &str) -> LibraryRequest {
        LibraryRequest {
            request: "one".into(),
            session: "test".into(),
            revision: revision.into(),
            query: None,
            board: None,
            source: Some(Source {
                kind,
                label: "test".into(),
                raw: raw.into(),
            }),
        }
    }

    #[tokio::test]
    async fn stale_import_returns_current_counts_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        let first = handle(&db, request(InputKind::Pgn, "e4 *\n\ne5 *", "0"))
            .await
            .unwrap();
        assert_eq!(first.rows[1].outcome, Outcome::Move);
        assert_eq!(first.rows[1].ply, Some(1));
        let stale = handle(&db, request(InputKind::Manual, "d4 d5", "0"))
            .await
            .unwrap();
        assert_eq!(stale.notice, Notice::Conflict);
        assert_eq!(stale.games, "1");
        assert_eq!(stale.revision, first.revision);
        let next = handle(
            &db,
            request(
                InputKind::Fen,
                "7k/8/8/8/8/8/8/7K b - - 0 42",
                &stale.revision,
            ),
        )
        .await
        .unwrap();
        assert_eq!((next.games.as_str(), next.studies.as_str()), ("1", "1"));
        assert_eq!(next.entries.len(), 2);
        assert!(next.entries[0].study);
    }

    #[tokio::test]
    async fn malformed_search_cannot_write_and_valid_search_uses_durable_rows() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        for cursor in ["0", "-1", "+1", "9223372036854775808", "invalid"] {
            let mut input = request(InputKind::Manual, "e4", "0");
            input.query = Some(SearchInput {
                player: "".into(),
                kind: Filter::All,
                result: None,
                before: Some(cursor.into()),
            });
            assert!(handle(&db, input).await.is_err());
        }
        assert_eq!(db.summary().await.unwrap().revision, 0);
        let mut input = request(InputKind::Pgn, "[White \"Анна\"]\n\n1.e4 1-0", "0");
        input.query = Some(SearchInput {
            player: "АННА".into(),
            kind: Filter::Games,
            result: Some("1-0".into()),
            before: None,
        });
        let reply = handle(&db, input).await.unwrap();
        assert_eq!(reply.entries[0].white, "Анна");
        assert_eq!(reply.entries[0].id, "1");
    }
}
