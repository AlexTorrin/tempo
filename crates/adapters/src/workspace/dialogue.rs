use super::{Cursor, Library, corrupt, parts, read, save_cursor};
use crate::store;
use game_library::{BoardView, NodeRef};
use memory::dialogue::{
    Action, Branch, Conversation, Exchange, MAX_TURNS, Revisions, SessionStore, Sessions, Turn,
};
use sqlx::{Error, Row, SqliteConnection as Db, query, query_scalar, sqlite::SqliteRow};

fn branch(row: &SqliteRow) -> Result<Branch, Error> {
    Ok(Branch {
        id: row.try_get("id")?,
        revision: row.try_get("depth")?,
        parent: row.try_get("parent")?,
        fork_turn: row.try_get("fork_turn")?,
    })
}

async fn revisions(db: &mut Db) -> Result<Revisions, Error> {
    let library = store::summary(db).await?.revision;
    let board = query_scalar("SELECT revision FROM workspace WHERE id=1")
        .fetch_one(db)
        .await?;
    Ok(Revisions { library, board })
}

impl SessionStore for Library {
    type Error = Error;

    async fn sessions(&self) -> Result<Sessions, Error> {
        let mut tx = self.0.begin().await?;
        let revisions = revisions(&mut tx).await?;
        let rows = query(
            "SELECT s.id,parent,fork_turn,depth FROM dialogue_sessions s
             JOIN dialogue_turns t ON t.id=s.head ORDER BY touched DESC",
        )
        .fetch_all(&mut *tx)
        .await?;
        let branches = rows.iter().map(branch).collect::<Result<_, _>>()?;
        tx.commit().await?;
        Ok(Sessions {
            revisions,
            branches,
        })
    }

    async fn dialogue(
        &self,
        expected: Revisions,
        action: Action,
    ) -> Result<Option<Conversation>, Error> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        let current = revisions(&mut tx).await?;
        if expected.library != current.library || expected.board != current.board {
            tx.rollback().await?;
            return Ok(None);
        }
        let library = current.library.checked_add(1).ok_or_else(corrupt)?;
        let (id, board) = match action {
            Action::Start(exchange) => append(&mut tx, None, exchange, library).await?,
            Action::Append { branch, exchange } => {
                append(&mut tx, Some(branch), exchange, library).await?
            }
            Action::Fork { branch, turn } => {
                let (_, turns) = history(&mut tx, branch).await?;
                if !turns.iter().any(|t| t.id == turn) {
                    return Err(Error::RowNotFound);
                }
                let id = create(&mut tx, Some(branch), turn, library).await?;
                (id, resume(&mut tx, turn, current.board).await?)
            }
            Action::Resume(id) => {
                let head = query_scalar(
                    "UPDATE dialogue_sessions SET touched=? WHERE id=? RETURNING head",
                )
                .bind(library)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                (id, resume(&mut tx, head, current.board).await?)
            }
        };
        let (branch, turns) = history(&mut tx, id).await?;
        query("UPDATE collection_state SET revision=revision+1 WHERE id=1")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(Conversation {
            revisions: Revisions {
                library,
                board: board.revision,
            },
            branch,
            turns,
            board,
        }))
    }
}

async fn create(db: &mut Db, parent: Option<i64>, head: i64, touched: i64) -> Result<i64, Error> {
    Ok(
        query("INSERT INTO dialogue_sessions(parent,fork_turn,head,touched) VALUES(?,?,?,?)")
            .bind(parent)
            .bind(parent.map(|_| head))
            .bind(head)
            .bind(touched)
            .execute(db)
            .await?
            .last_insert_rowid(),
    )
}

async fn checked_view(db: &mut Db, cursor: &Cursor) -> Result<BoardView, Error> {
    let view = read::view(db, cursor).await?.ok_or(Error::RowNotFound)?;
    view.replay().ok_or_else(corrupt)?;
    Ok(view)
}

async fn append(
    db: &mut Db,
    session: Option<i64>,
    exchange: Exchange,
    touched: i64,
) -> Result<(i64, BoardView), Error> {
    if !exchange.valid() {
        return Err(Error::InvalidArgument("Invalid dialogue exchange".into()));
    }
    let cursor = Cursor::read(db).await?;
    let view = checked_view(db, &cursor).await?;
    let (source, review) = parts(cursor.node);
    let (previous, depth): (Option<i64>, i64) = match session {
        None => (None, 0),
        Some(id) => sqlx::query_as(
            "SELECT head,depth FROM dialogue_sessions s JOIN dialogue_turns t ON t.id=s.head WHERE s.id=?",
        ).bind(id).fetch_one(&mut *db).await?,
    };
    if depth >= MAX_TURNS {
        return Err(Error::InvalidArgument("Dialogue limit reached".into()));
    }
    let head = query(
        "INSERT INTO dialogue_turns(previous,depth,player,coach,board_revision,record_id,
         source_node,review_node,black,fen) VALUES(?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(previous)
    .bind(depth + 1)
    .bind(exchange.player)
    .bind(exchange.coach)
    .bind(cursor.revision)
    .bind(view.record)
    .bind(source)
    .bind(review)
    .bind(cursor.black)
    .bind(&view.position.fen)
    .execute(&mut *db)
    .await?
    .last_insert_rowid();
    let id = if let Some(id) = session {
        query("UPDATE dialogue_sessions SET head=?,touched=? WHERE id=?")
            .bind(head)
            .bind(touched)
            .bind(id)
            .execute(db)
            .await?;
        id
    } else {
        create(db, None, head, touched).await?
    };
    Ok((id, view))
}

async fn resume(db: &mut Db, head: i64, revision: i64) -> Result<BoardView, Error> {
    let row =
        query("SELECT record_id,source_node,review_node,black,fen FROM dialogue_turns WHERE id=?")
            .bind(head)
            .fetch_one(&mut *db)
            .await?;
    let node = match row.try_get("source_node")? {
        Some(id) => NodeRef::Source(id),
        None => NodeRef::Hypothesis(row.try_get("review_node")?),
    };
    let mut cursor = Cursor {
        revision,
        record: Some(row.try_get("record_id")?),
        node: Some(node),
        black: row.try_get("black")?,
        default_board: false,
    };
    save_cursor(db, &mut cursor).await?;
    let view = checked_view(db, &cursor).await?;
    if view.position.fen != row.try_get::<String, _>("fen")? {
        return Err(corrupt());
    }
    Ok(view)
}

async fn history(db: &mut Db, id: i64) -> Result<(Branch, Vec<Turn>), Error> {
    let rows = query(
        "WITH RECURSIVE chain(turn) AS (
            SELECT head FROM dialogue_sessions WHERE id=?1
            UNION ALL SELECT previous FROM dialogue_turns JOIN chain ON id=turn
            WHERE previous IS NOT NULL LIMIT ?2
         )
         SELECT s.id,s.parent,s.fork_turn,t.id AS turn,t.depth,t.player,t.coach,t.board_revision,t.created
         FROM chain JOIN dialogue_turns t ON t.id=turn JOIN dialogue_sessions s ON s.id=?1
         ORDER BY t.id",
    ).bind(id).bind(MAX_TURNS+1).fetch_all(db).await?;
    let branch = branch(rows.last().ok_or(Error::RowNotFound)?)?;
    let mut turns = Vec::new();
    for row in rows {
        let exchange = Exchange {
            player: row.try_get("player")?,
            coach: row.try_get("coach")?,
        };
        if !exchange.valid() || row.try_get::<i64, _>("depth")? != turns.len() as i64 + 1 {
            return Err(corrupt());
        }
        turns.push(Turn {
            id: row.try_get("turn")?,
            exchange,
            board_revision: row.try_get("board_revision")?,
            created_utc: row.try_get("created")?,
        });
    }
    Ok((branch, turns))
}
