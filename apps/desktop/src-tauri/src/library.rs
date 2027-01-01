use crate::accounts::{AccountAction, AccountResult, AccountRow, Accounts};
use crate::board::{WorkspaceInput, WorkspaceReply, id, number};
use adapters::Library;
use game_library::Collection;
use game_library::{
    BatchError, Decision, Format, Import, KindFilter, Problem, Saved, Search, WorkspaceStore,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::SystemTime,
};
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
    pub action: Option<LibraryAction>,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum LibraryAction {
    SaveTemporary {
        board: String,
    },
    Accounts(AccountAction),
    Backup,
    ListBackups,
    Restore {
        name: String,
        board: String,
    },
    Collect {
        game: String,
        name: String,
        add: bool,
    },
    Export {
        record: String,
        revision: String,
        comments: bool,
    },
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
    collection: Option<String>,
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
        let mut search =
            Search::new(&self.player, kind, self.result.clone(), before).map_err(|_| ())?;
        if let Some(name) = &self.collection {
            search.collection = Some(Collection::new(name).ok_or(())?);
        }
        Ok(search)
    }
}

#[derive(Serialize, TS)]
pub struct GameEntry {
    collections: Vec<String>,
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
    TemporarySaved,
    TemporarySaveFailed,
    BackupFailed,
    BackupCreated,
    RestoreFailed,
    Restored,
    CollectionFailed,
    ExportFailed,
    Collected,
    Removed,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub restored_engine: Option<String>,
    progress: crate::background::Progress,
    accounts: Vec<AccountRow>,
    offline: bool,
    account_result: Option<AccountResult>,
    backups: Vec<String>,
    #[serde(skip)]
    pub pgn: Option<String>,
    pub exported: Option<String>,
    collections: Vec<String>,
    request: String,
    pub session: String,
    revision: String,
    games: String,
    studies: String,
    pub notice: Notice,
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

pub fn write_export(directory: &Path, body: &str, extension: &str) -> io::Result<String> {
    fs::create_dir_all(directory)?;
    if directory.symlink_metadata()?.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let path = directory.join(format!("tempo-{stamp}.{extension}"));
    let mut file = fs::File::create_new(&path)?;
    if let Err(e) = file
        .write_all(body.as_bytes())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(path.display().to_string())
}

async fn action(
    db: &Library,
    input: &LibraryRequest,
    backups: &mut Vec<String>,
) -> Result<(Notice, Option<String>), ()> {
    match &input.action {
        Some(LibraryAction::SaveTemporary { board }) => {
            let result = db
                .save_current_temporary(number(board)?, number(&input.revision)?)
                .await;
            let notice = match result {
                Ok(adapters::TemporarySave::Saved { .. }) => Notice::TemporarySaved,
                Ok(
                    adapters::TemporarySave::Conflict { .. }
                    | adapters::TemporarySave::Invalid(game_library::TemporaryError::Conflict),
                ) => Notice::Conflict,
                _ => Notice::TemporarySaveFailed,
            };
            Ok((notice, None))
        }
        None | Some(LibraryAction::Accounts(_)) => Ok((Notice::Ready, None)),
        Some(LibraryAction::Backup) => match db.backup().await {
            Ok(name) => {
                backups.push(name);
                Ok((Notice::BackupCreated, None))
            }
            Err(_) => Ok((Notice::BackupFailed, None)),
        },
        Some(LibraryAction::ListBackups) => match db.backups() {
            Ok(names) => {
                *backups = names;
                Ok((Notice::Ready, None))
            }
            Err(_) => Ok((Notice::BackupFailed, None)),
        },
        Some(LibraryAction::Restore { name, board }) => {
            let notice = match db
                .restore(name, number(&input.revision)?, number(board)?)
                .await
            {
                Ok(true) => Notice::Restored,
                Ok(false) => Notice::Conflict,
                Err(_) => Notice::RestoreFailed,
            };
            Ok((notice, None))
        }
        Some(LibraryAction::Collect { game, name, add }) => {
            let Some(name) = Collection::new(name) else {
                return Ok((Notice::CollectionFailed, None));
            };
            let updated = db
                .collect(number(&input.revision)?, id(game)?, &name, *add)
                .await
                .map_err(|_| ())?;
            let notice = match (updated, add) {
                (false, _) => Notice::CollectionFailed,
                (true, true) => Notice::Collected,
                (true, false) => Notice::Removed,
            };
            Ok((notice, None))
        }
        Some(LibraryAction::Export {
            record,
            revision,
            comments,
        }) => {
            let pgn = db
                .export(id(record)?, number(revision)?, *comments)
                .await
                .map_err(|_| ())?;
            Ok((
                if pgn.is_some() {
                    Notice::Ready
                } else {
                    Notice::ExportFailed
                },
                pgn,
            ))
        }
    }
}

#[cfg(test)]
pub async fn handle(db: &Library, input: LibraryRequest) -> Result<LibraryReply, ()> {
    dispatch(db, &Accounts::default(), input).await
}

pub async fn dispatch(
    db: &Library,
    accounts: &Accounts,
    input: LibraryRequest,
) -> Result<LibraryReply, ()> {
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
    if [
        input.source.is_some(),
        input.board.is_some(),
        input.action.is_some(),
    ]
    .into_iter()
    .filter(|v| *v)
    .count()
        > 1
    {
        return Err(());
    }
    let change = input
        .board
        .as_ref()
        .map(WorkspaceInput::validated)
        .transpose()?;
    let _restore = if matches!(input.action, Some(LibraryAction::Restore { .. })) {
        Some(accounts.stop_all().await)
    } else {
        None
    };
    let account_result = match &input.action {
        Some(LibraryAction::Accounts(action)) => Some(
            accounts
                .run(db, &input.session, number(&input.revision)?, action)
                .await?,
        ),
        _ => None,
    };
    let mut backups = vec![];
    let (mut notice, pgn) = action(db, &input, &mut backups).await?;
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
        restored_engine: None,
        progress: accounts.progress(db).await?,
        accounts: crate::accounts::rows(db).await?,
        offline: accounts.offline(),
        account_result,
        backups,
        pgn,
        exported: None,
        collections: page.collections,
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
                collections: entry.collections,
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

    #[tokio::test]
    async fn collection_actions_reject_mixed_writes_and_stale_revisions() {
        let dir = tempfile::tempdir().unwrap();
        let db = Library::open(dir.path()).await.unwrap();
        let mut input = request(InputKind::Manual, "e4", "0");
        let collect = || LibraryAction::Collect {
            game: "1".into(),
            name: "Test".into(),
            add: true,
        };
        input.action = Some(collect());
        assert!(handle(&db, input).await.is_err());
        assert_eq!(db.summary().await.unwrap().revision, 0);
        handle(&db, request(InputKind::Manual, "e4", "0"))
            .await
            .unwrap();
        for (revision, notice) in [("0", Notice::CollectionFailed), ("1", Notice::Collected)] {
            let mut input = request(InputKind::Manual, "", revision);
            input.source = None;
            input.action = Some(collect());
            assert_eq!(handle(&db, input).await.unwrap().notice, notice);
        }
        assert!(
            serde_json::from_str::<LibraryAction>(
                r#"{"Export":{"record":"1","revision":"1","comments":true,"path":"/tmp/test"}}"#
            )
            .is_err()
        );
    }

    fn request(kind: InputKind, raw: &str, revision: &str) -> LibraryRequest {
        LibraryRequest {
            request: "one".into(),
            session: "test".into(),
            revision: revision.into(),
            query: None,
            action: None,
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
                collection: None,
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
            collection: None,
        });
        let reply = handle(&db, input).await.unwrap();
        assert_eq!(reply.entries[0].white, "Анна");
        assert_eq!(reply.entries[0].id, "1");
    }
}
