use game_library::{BoardPosition, BoardStep, BoardView, NodeRef};
use sqlx::{Error, SqliteConnection as Db, query_as, query_scalar};

pub(super) fn corrupt() -> Error {
    Error::Protocol("Workspace storage invariants failed".into())
}

pub(super) fn parts(node: Option<NodeRef>) -> (Option<i64>, Option<i64>) {
    match node {
        Some(NodeRef::Source(id)) => (Some(id), None),
        Some(NodeRef::Hypothesis(id)) => (None, Some(id)),
        None => (None, None),
    }
}

pub(super) struct Cursor {
    pub revision: i64,
    pub record: Option<i64>,
    pub node: Option<NodeRef>,
    pub black: bool,
    pub default_board: bool,
}

impl Cursor {
    pub async fn read(db: &mut Db) -> Result<Self, Error> {
        let (revision, record, source, review, black, default_board): (
            i64,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            bool,
            bool,
        ) = query_as(
            "SELECT revision,record_id,source_node,review_node,black,default_board FROM workspace WHERE id=1",
        )
        .fetch_one(db)
        .await?;
        Ok(Self {
            revision,
            record,
            black,
            default_board,
            node: source
                .map(NodeRef::Source)
                .or_else(|| review.map(NodeRef::Hypothesis)),
        })
    }
}

pub(super) struct Node {
    pub step: BoardStep,
    pub parent: Option<NodeRef>,
    pub fen: String,
    pub comments: String,
}

pub(super) async fn node(db: &mut Db, record: i64, key: NodeRef) -> Result<Option<Node>, Error> {
    type Stored = (
        Option<i64>,
        Option<i64>,
        i64,
        String,
        Option<String>,
        String,
    );
    let row: Option<Stored> = match key {
        NodeRef::Source(id) => {
            query_as(
                "SELECT n.parent,NULL,n.ply,p.fen,n.san,n.comments FROM nodes n
             JOIN positions p ON p.id=n.position_id WHERE n.record_id=? AND n.id=?",
            )
            .bind(record)
            .bind(id)
            .fetch_optional(db)
            .await?
        }
        NodeRef::Hypothesis(id) => {
            query_as(
                "SELECT source_parent,review_parent,ply,fen,san,'[]' FROM review_nodes
             WHERE record_id=? AND id=?",
            )
            .bind(record)
            .bind(id)
            .fetch_optional(db)
            .await?
        }
    };
    row.map(|(source, review, ply, fen, san, comments)| {
        let comments: Vec<String> = serde_json::from_str(&comments).map_err(|_| corrupt())?;
        Ok(Node {
            step: BoardStep {
                node: key,
                san,
                ply: usize::try_from(ply).map_err(|_| corrupt())?,
            },
            parent: source
                .map(NodeRef::Source)
                .or_else(|| review.map(NodeRef::Hypothesis)),
            fen,
            comments: comments.join("\n").chars().take(4096).collect(),
        })
    })
    .transpose()
}

pub(super) async fn root(db: &mut Db, record: i64) -> Result<NodeRef, Error> {
    let id = query_scalar("SELECT id FROM nodes WHERE record_id=? AND parent IS NULL")
        .bind(record)
        .fetch_one(db)
        .await?;
    Ok(NodeRef::Source(id))
}

pub(super) async fn children(
    db: &mut Db,
    record: i64,
    key: NodeRef,
) -> Result<Vec<BoardStep>, Error> {
    let mut children = Vec::new();
    if let NodeRef::Source(id) = key {
        let rows: Vec<(i64, Option<String>, i64)> = query_as(
            "SELECT id,san,ply FROM nodes WHERE record_id=? AND parent=? ORDER BY branch,id LIMIT 50000",
        ).bind(record).bind(id).fetch_all(&mut *db).await?;
        children.extend(rows.into_iter().map(|(id, san, ply)| BoardStep {
            node: NodeRef::Source(id),
            san,
            ply: ply as usize,
        }));
    }
    let (source, review) = parts(Some(key));
    let rows: Vec<(i64, Option<String>, i64)> = query_as(
        "SELECT id,san,ply FROM review_nodes WHERE record_id=?
         AND (source_parent=? OR review_parent=?) ORDER BY id LIMIT 50000",
    )
    .bind(record)
    .bind(source)
    .bind(review)
    .fetch_all(db)
    .await?;
    children.extend(rows.into_iter().map(|(id, san, ply)| BoardStep {
        node: NodeRef::Hypothesis(id),
        san,
        ply: ply as usize,
    }));
    Ok(children)
}

type Edge = (NodeRef, BoardStep, String);

async fn variations(db: &mut Db, record: i64) -> Result<Option<Vec<Edge>>, Error> {
    type Row = (
        bool,
        i64,
        Option<i64>,
        Option<i64>,
        String,
        i64,
        String,
        i64,
    );
    let rows: Vec<Row> = query_as(
        "SELECT 0 AS trial,id,parent,NULL,san,ply,uci,branch FROM nodes
         WHERE record_id=? AND parent IS NOT NULL
         UNION ALL
         SELECT 1,id,source_parent,review_parent,san,ply,uci,0 FROM review_nodes
         WHERE record_id=? ORDER BY trial,branch,id LIMIT 2049",
    )
    .bind(record)
    .bind(record)
    .fetch_all(db)
    .await?;
    if rows.len() > 2048 {
        return Ok(None);
    }
    let mut edges = Vec::with_capacity(rows.len());
    for (trial, id, source, review, san, ply, uci, _) in rows {
        let parent = source
            .map(NodeRef::Source)
            .or_else(|| review.map(NodeRef::Hypothesis))
            .ok_or_else(corrupt)?;
        let step = BoardStep {
            node: if trial {
                NodeRef::Hypothesis(id)
            } else {
                NodeRef::Source(id)
            },
            san: Some(san),
            ply: usize::try_from(ply).map_err(|_| corrupt())?,
        };
        edges.push((parent, step, uci));
    }
    Ok(Some(edges))
}

pub(super) async fn view(db: &mut Db, cursor: &Cursor) -> Result<Option<BoardView>, Error> {
    if cursor.default_board {
        return Ok(None);
    }
    let (Some(record), Some(key)) = (cursor.record, cursor.node) else {
        return Ok(None);
    };
    let current = node(db, record, key).await?.ok_or_else(corrupt)?;
    let position = BoardPosition::read(&current.fen).ok_or_else(corrupt)?;
    let mut path = vec![];
    let mut ancestor = Some(key);
    let mut root_fen = String::new();
    while let Some(key) = ancestor {
        if path.len() > 10_000 {
            return Err(corrupt());
        }
        let next = node(db, record, key).await?.ok_or_else(corrupt)?;
        ancestor = next.parent;
        if ancestor.is_none() {
            root_fen = next.fen;
        }
        path.push(next.step);
    }
    path.reverse();
    let (game, label): (i64, String) = query_as(
        "SELECT r.game_id,i.label FROM records r JOIN imports i ON i.id=r.import_id WHERE r.id=?",
    )
    .bind(record)
    .fetch_one(&mut *db)
    .await?;
    let (previous_source, next_source) = query_as(
        "SELECT (SELECT max(id) FROM records WHERE game_id=? AND id<?),
                (SELECT min(id) FROM records WHERE game_id=? AND id>?)",
    )
    .bind(game)
    .bind(record)
    .bind(game)
    .bind(record)
    .fetch_one(&mut *db)
    .await?;
    Ok(Some(BoardView {
        root_fen,
        revision: cursor.revision,
        game,
        record,
        label: label.chars().take(256).collect(),
        previous_source,
        next_source,
        node: key,
        parent: current.parent,
        black: cursor.black,
        position,
        path,
        variations: variations(db, record).await?,
        children: children(db, record, key).await?,
        comments: current.comments,
    }))
}
