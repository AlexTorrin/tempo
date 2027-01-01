use crate::Library;
use game_library::{BoardAction, BoardNotice, BoardState, Hypothesis, NodeRef, WorkspaceStore};
use sqlx::{Connection, Error, SqliteConnection as Db, query, query_scalar};
mod dialogue;
mod read;
use read::{Cursor, corrupt, node, parts, root};

async fn open(
    db: &mut Db,
    cursor: &mut Cursor,
    game: i64,
    record: Option<i64>,
) -> Result<BoardNotice, Error> {
    let selected: Option<i64> = query_scalar(
        "SELECT id FROM records WHERE game_id=? AND (? IS NULL OR id=?) ORDER BY id LIMIT 1",
    )
    .bind(game)
    .bind(record)
    .bind(record)
    .fetch_optional(&mut *db)
    .await?;
    let Some(mut selected) = selected else {
        return Ok(BoardNotice::Missing);
    };
    if record.is_none()
        && let Some(previous) = cursor.record
    {
        let same: bool =
            query_scalar("SELECT EXISTS(SELECT 1 FROM records WHERE id=? AND game_id=?)")
                .bind(previous)
                .bind(game)
                .fetch_one(&mut *db)
                .await?;
        if same {
            selected = previous;
        }
    }
    if cursor.record != Some(selected) {
        cursor.node = Some(root(db, selected).await?);
        cursor.record = Some(selected);
    }
    cursor.default_board = false;
    Ok(BoardNotice::Ready)
}

async fn play(
    db: &mut Db,
    cursor: &mut Cursor,
    record: i64,
    key: NodeRef,
    uci: &str,
) -> Result<BoardNotice, Error> {
    let current = node(db, record, key).await?.ok_or_else(corrupt)?;
    let hypothesis = match Hypothesis::play(&current.fen, current.step.ply, uci) {
        Ok(hypothesis) => hypothesis,
        Err(notice) => return Ok(notice),
    };
    if let Some(child) = existing_move(db, record, key, &hypothesis.played.uci).await? {
        cursor.node = Some(child);
        return Ok(BoardNotice::Ready);
    }
    let count: i64 = query_scalar("SELECT count(*) FROM review_nodes WHERE record_id=?")
        .bind(record)
        .fetch_one(&mut *db)
        .await?;
    if count >= game_library::MAX_NODES as i64 {
        return Ok(BoardNotice::Limit);
    }
    let (source, review) = parts(Some(key));
    let id = query(
        "INSERT INTO review_nodes(record_id,source_parent,review_parent,ply,fen,uci,san)
         VALUES(?,?,?,?,?,?,?)",
    )
    .bind(record)
    .bind(source)
    .bind(review)
    .bind(hypothesis.ply as i64)
    .bind(hypothesis.position.fen)
    .bind(hypothesis.played.uci)
    .bind(hypothesis.played.san)
    .execute(db)
    .await?
    .last_insert_rowid();
    cursor.node = Some(NodeRef::Hypothesis(id));
    Ok(BoardNotice::Ready)
}

async fn existing_move(
    db: &mut Db,
    record: i64,
    key: NodeRef,
    uci: &str,
) -> Result<Option<NodeRef>, Error> {
    let (source, review) = parts(Some(key));
    let imported: Option<i64> = query_scalar(
        "SELECT id FROM nodes WHERE record_id=? AND parent=? AND uci=? ORDER BY branch,id LIMIT 1",
    )
    .bind(record)
    .bind(source)
    .bind(uci)
    .fetch_optional(&mut *db)
    .await?;
    if let Some(id) = imported {
        return Ok(Some(NodeRef::Source(id)));
    }
    let review: Option<i64> = query_scalar(
        "SELECT id FROM review_nodes WHERE record_id=? AND (source_parent=? OR review_parent=?) AND uci=? LIMIT 1",
    ).bind(record).bind(source).bind(review).bind(uci).fetch_optional(db).await?;
    Ok(review.map(NodeRef::Hypothesis))
}

async fn apply(
    db: &mut Db,
    cursor: &mut Cursor,
    action: BoardAction,
) -> Result<BoardNotice, Error> {
    if let BoardAction::Open { game, record } = action {
        return open(db, cursor, game, record).await;
    }
    let (Some(record), Some(key)) = (cursor.record, cursor.node) else {
        return Ok(BoardNotice::Missing);
    };
    match action {
        BoardAction::Default => cursor.default_board = true,
        BoardAction::SelectTemporary(_) => return Ok(BoardNotice::Missing),
        BoardAction::Select(target) => {
            if node(db, record, target).await?.is_none() {
                return Ok(BoardNotice::Missing);
            }
            cursor.node = Some(target);
        }
        BoardAction::Play(uci) => return play(db, cursor, record, key, &uci).await,
        BoardAction::PlayLine(_) => unreachable!("handled before single actions"),
        BoardAction::Back => {
            cursor.node = node(db, record, key)
                .await?
                .ok_or_else(corrupt)?
                .parent
                .or(Some(key))
        }
        BoardAction::First => cursor.node = Some(root(db, record).await?),
        BoardAction::Forward => {
            cursor.node = read::children(db, record, key)
                .await?
                .first()
                .map(|n| n.node)
                .or(Some(key))
        }
        BoardAction::Flip => cursor.black = !cursor.black,
        BoardAction::Open { .. } => unreachable!(),
    }
    Ok(BoardNotice::Ready)
}

async fn save_cursor(db: &mut Db, cursor: &mut Cursor) -> Result<(), Error> {
    cursor.revision = cursor.revision.checked_add(1).ok_or_else(corrupt)?;
    let (source, review) = parts(cursor.node);
    query("UPDATE workspace SET revision=?,record_id=?,source_node=?,review_node=?,black=?,default_board=? WHERE id=1")
        .bind(cursor.revision).bind(cursor.record).bind(source).bind(review).bind(cursor.black).bind(cursor.default_board)
        .execute(db).await?;
    Ok(())
}

async fn apply_staged(
    db: &mut Db,
    cursor: &mut Cursor,
    staged: &mut crate::temporary::Session,
    expected: i64,
    action: BoardAction,
) -> Result<BoardNotice, Error> {
    if expected != cursor.revision {
        return Ok(BoardNotice::Conflict);
    }
    let notice = match action {
        BoardAction::Default => {
            cursor.default_board = true;
            BoardNotice::Ready
        }
        BoardAction::Open { game, record } => open(db, cursor, game, record).await?,
        BoardAction::PlayLine(moves) => {
            if !(1..=256).contains(&moves.len()) {
                return Ok(BoardNotice::Limit);
            }
            if cursor.default_board {
                let mut trial = staged.clone();
                for uci in moves {
                    let notice = trial.apply(BoardAction::Play(uci));
                    if notice != BoardNotice::Ready {
                        return Ok(notice);
                    }
                }
                *staged = trial;
            } else {
                let mut savepoint = db.begin().await?;
                let start = cursor.node;
                for uci in moves {
                    let notice = apply(&mut savepoint, cursor, BoardAction::Play(uci)).await?;
                    if notice != BoardNotice::Ready {
                        savepoint.rollback().await?;
                        cursor.node = start;
                        return Ok(notice);
                    }
                }
                savepoint.commit().await?;
            }
            BoardNotice::Ready
        }
        other if cursor.default_board => {
            let notice = staged.apply(other);
            cursor.black = staged.board.view().black;
            notice
        }
        other => apply(db, cursor, other).await?,
    };
    if notice == BoardNotice::Ready {
        save_cursor(db, cursor).await?;
    }
    Ok(notice)
}

impl WorkspaceStore for Library {
    type Error = Error;

    async fn workspace(&self, change: Option<(i64, BoardAction)>) -> Result<BoardState, Error> {
        let mut session = self.2.lock().await;
        let mut tx = if change.is_some() {
            self.0.begin_with("BEGIN IMMEDIATE").await?
        } else {
            self.0.begin().await?
        };
        let mut cursor = Cursor::read(&mut tx).await?;
        let mut staged = session.at(cursor.revision, cursor.black);
        let mut notice = BoardNotice::Ready;
        if let Some((expected, action)) = change {
            notice = apply_staged(&mut tx, &mut cursor, &mut staged, expected, action).await?;
        }
        let mut state = board_state(&mut tx, &cursor, notice).await?;
        if cursor.default_board {
            state.temporary = Some(staged.board.view());
        } else {
            staged = Default::default();
        }
        tx.commit().await?;
        staged.revision = cursor.default_board.then_some(cursor.revision);
        *session = staged;
        Ok(state)
    }
}

impl Library {
    /// Resolve a teaching note under both revision guards, then replay its exact
    /// source occurrence before committing any workspace change.
    pub async fn open_example(
        &self,
        expected: memory::dialogue::Revisions,
        id: i64,
    ) -> Result<bool, Error> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        let mut cursor = Cursor::read(&mut tx).await?;
        if cursor.revision != expected.board
            || crate::store::summary(&mut tx).await?.revision != expected.library
        {
            return Ok(false);
        }
        let (record, node): (i64, i64) = sqlx::query_as(
            "SELECT n.record_id,n.id FROM memories m JOIN nodes n ON n.id=m.node
             WHERE m.id=? AND m.scope=3",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        cursor.record = Some(record);
        cursor.node = Some(NodeRef::Source(node));
        cursor.default_board = false;
        let view = read::view(&mut tx, &cursor).await?.ok_or_else(corrupt)?;
        view.replay().ok_or_else(corrupt)?;
        save_cursor(&mut tx, &mut cursor).await?;
        tx.commit().await?;
        Ok(true)
    }
}

async fn board_state(
    db: &mut Db,
    cursor: &Cursor,
    notice: BoardNotice,
) -> Result<BoardState, Error> {
    Ok(BoardState {
        revision: cursor.revision,
        notice,
        view: read::view(db, cursor).await?,
        temporary: None,
    })
}

pub(crate) async fn current(db: &mut Db) -> Result<BoardState, Error> {
    let cursor = Cursor::read(db).await?;
    board_state(db, &cursor, BoardNotice::Ready).await
}

pub(crate) async fn validate_cursor(db: &mut Db) -> Result<(), Error> {
    let mut cursor = Cursor::read(db).await?;
    // Validate the remembered source even while the default board is selected.
    cursor.default_board = false;
    read::view(db, &cursor).await?;
    Ok(())
}

/// Stage an exact source selection in the caller's write transaction.
pub(crate) async fn select_source(
    db: &mut Db,
    expected: i64,
    game: i64,
    record: i64,
    source: i64,
) -> Result<BoardState, Error> {
    let mut cursor = Cursor::read(db).await?;
    let notice = if cursor.revision != expected {
        BoardNotice::Conflict
    } else if open(db, &mut cursor, game, Some(record)).await? != BoardNotice::Ready {
        BoardNotice::Missing
    } else {
        apply(
            db,
            &mut cursor,
            BoardAction::Select(NodeRef::Source(source)),
        )
        .await?
    };
    if notice != BoardNotice::Ready {
        return Ok(BoardState {
            revision: cursor.revision,
            notice,
            view: None,
            temporary: None,
        });
    }
    save_cursor(db, &mut cursor).await?;
    Ok(BoardState {
        revision: cursor.revision,
        notice,
        view: read::view(db, &cursor).await?,
        temporary: None,
    })
}
