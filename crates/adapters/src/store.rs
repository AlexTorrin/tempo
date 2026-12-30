use crate::Library;
use game_library::{Decision, Game, Identity, Import, LibraryStore, Record, Saved};
use sha2::{Digest, Sha256};
use sqlx::{Error, SqliteConnection as Db, query, query_as, query_scalar};

pub(crate) fn digest(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

impl LibraryStore for Library {
    type Error = Error;

    async fn save(&self, import: &Import<'_>) -> Result<Vec<Saved>, Error> {
        Ok(self.save_at(import, None).await?.1)
    }
}

use crate::Summary;

pub(crate) async fn summary(db: &mut Db) -> Result<Summary, Error> {
    let (revision, games, studies) = query_as(
        "SELECT (SELECT coalesce(max(id),0) FROM imports) + (SELECT revision FROM collection_state)
         + (SELECT coalesce(max(id),0) FROM account_games),
         count(*) FILTER(WHERE kind='game'), count(*) FILTER(WHERE kind='study') FROM games",
    )
    .fetch_one(db)
    .await?;
    Ok(Summary {
        revision,
        games,
        studies,
    })
}

impl Library {
    pub async fn summary(&self) -> Result<Summary, Error> {
        let mut connection = self.0.acquire().await?;
        summary(&mut connection).await
    }

    /// An empty result for a nonempty import signals a revision conflict.
    pub async fn save_at(
        &self,
        import: &Import<'_>,
        expected: Option<i64>,
    ) -> Result<(Summary, Vec<Saved>), Error> {
        self.save_guarded(import, expected, None).await
    }

    pub(crate) async fn save_guarded(
        &self,
        import: &Import<'_>,
        expected: Option<i64>,
        board: Option<i64>,
    ) -> Result<(Summary, Vec<Saved>), Error> {
        // Serialize the lookup and insert, including across independent pools.
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        if !guards_match(&mut tx, expected, board).await? {
            let current = summary(&mut tx).await?;
            tx.rollback().await?;
            return Ok((current, vec![]));
        }
        let raw = import.batch().source;
        let existing: Option<i64> = query_scalar(
            "SELECT id FROM imports WHERE format=? AND digest=? AND raw=? AND label=?
             AND NOT EXISTS(SELECT 1 FROM records r JOIN online_games o USING(game_id)
                            WHERE r.import_id=imports.id)",
        )
        .bind(import.format().name())
        .bind(digest(raw))
        .bind(raw.as_bytes())
        .bind(import.label())
        .fetch_optional(&mut *tx)
        .await?;
        let id = match existing {
            Some(id) => id,
            None => query("INSERT INTO imports(format,label,digest,raw) VALUES(?,?,?,?)")
                .bind(import.format().name())
                .bind(import.label())
                .bind(digest(raw))
                .bind(raw.as_bytes())
                .execute(&mut *tx)
                .await?
                .last_insert_rowid(),
        };
        let mut saved = Vec::new();
        let mut offset = 0;
        for (index, record) in import.batch().records.iter().enumerate() {
            let ordinal = index + 1;
            let item = if existing.is_some() {
                previous(&mut tx, id, ordinal, record).await?
            } else {
                insert_record(&mut tx, id, ordinal, offset, record, None).await?
            };
            saved.push(item);
            offset += record.raw.len();
        }
        let current = summary(&mut tx).await?;
        tx.commit().await?;
        Ok((current, saved))
    }
}

async fn guards_match(
    db: &mut Db,
    expected: Option<i64>,
    board: Option<i64>,
) -> Result<bool, Error> {
    if let Some(board) = board {
        let valid: bool =
            query_scalar("SELECT revision=? AND default_board FROM workspace WHERE id=1")
                .bind(board)
                .fetch_one(&mut *db)
                .await?;
        if !valid {
            return Ok(false);
        }
    }
    match expected {
        Some(revision) => Ok(summary(db).await?.revision == revision),
        None => Ok(true),
    }
}

async fn previous(
    db: &mut Db,
    import_id: i64,
    ordinal: usize,
    record: &Record<'_>,
) -> Result<Saved, Error> {
    let (game_id, conflict): (Option<i64>, Option<i64>) = query_as(
        "SELECT r.game_id,g.ambiguous_with FROM records r LEFT JOIN games g ON g.id=r.game_id
         WHERE r.import_id=? AND r.ordinal=? AND r.digest=?",
    )
    .bind(import_id)
    .bind(ordinal as i64)
    .bind(digest(record.raw))
    .fetch_one(db)
    .await?;
    let decision = match (&record.parsed, game_id, conflict) {
        (Err(e), None, _) => Decision::Rejected {
            ply: e.ply,
            problem: e.problem.clone(),
        },
        (Ok(_), Some(_), Some(candidate)) => Decision::Ambiguous { candidate },
        (Ok(_), Some(_), None) => Decision::Duplicate,
        _ => {
            return Err(Error::Protocol(
                "Stored record disagrees with import".into(),
            ));
        }
    };
    Ok(Saved {
        import_id,
        game_id,
        ordinal,
        decision,
    })
}

pub(crate) async fn insert_record(
    db: &mut Db,
    import_id: i64,
    ordinal: usize,
    offset: usize,
    record: &Record<'_>,
    online_id: Option<i64>,
) -> Result<Saved, Error> {
    let (game_id, decision, tags, ply, problem) = match &record.parsed {
        Ok(game) => {
            let (id, decision) = match online_id {
                Some(id) => (id, Decision::Duplicate),
                None => resolve(db, game, record.raw).await?,
            };
            (
                Some(id),
                decision,
                Some(serde_json::json!(game.tags).to_string()),
                None,
                None,
            )
        }
        Err(e) => (
            None,
            Decision::Rejected {
                ply: e.ply,
                problem: e.problem.clone(),
            },
            None,
            Some(e.ply as i64),
            Some(format!("{:?}", e.problem)),
        ),
    };
    let record_id = query("INSERT INTO records(import_id,ordinal,byte_start,byte_len,digest,game_id,tags,error_ply,problem)
        VALUES(?,?,?,?,?,?,?,?,?)")
        .bind(import_id).bind(ordinal as i64).bind(offset as i64).bind(record.raw.len() as i64)
        .bind(digest(record.raw)).bind(game_id).bind(tags).bind(ply).bind(problem)
        .execute(&mut *db).await?.last_insert_rowid();
    if let Ok(game) = &record.parsed {
        insert_nodes(db, record_id, game).await?;
        // The first immutable source remains the idempotency marker after completion.
        query(
            "INSERT INTO quick_jobs(game_id)
             SELECT id FROM games WHERE id=? AND kind='game'
             AND (SELECT min(id) FROM records WHERE game_id=games.id)=?
             AND EXISTS(SELECT 1 FROM nodes WHERE record_id=? AND parent IS NOT NULL)",
        )
        .bind(game_id)
        .bind(record_id)
        .bind(record_id)
        .execute(db)
        .await?;
    }
    Ok(Saved {
        import_id,
        game_id,
        ordinal,
        decision,
    })
}

async fn resolve(db: &mut Db, game: &Game, raw: &str) -> Result<(i64, Decision), Error> {
    let exact: Option<(i64, Option<i64>)> = query_as(
        "SELECT g.id,g.ambiguous_with FROM records r JOIN imports i ON i.id=r.import_id
         JOIN games g ON g.id=r.game_id WHERE r.digest=? AND substr(i.raw,r.byte_start+1,r.byte_len)=?
         AND NOT EXISTS(SELECT 1 FROM online_games WHERE game_id=g.id)"
    ).bind(digest(raw)).bind(raw.as_bytes()).fetch_optional(&mut *db).await?;
    if let Some((id, candidate)) = exact {
        return Ok((
            id,
            candidate.map_or(Decision::Duplicate, |candidate| Decision::Ambiguous {
                candidate,
            }),
        ));
    }
    let key = Identity::of(game);
    let candidates: Vec<(i64, String)> = query_as(
        "SELECT id,context FROM games WHERE kind=? AND white=? AND black=? AND played_on=?
         AND root_fen=? AND moves=? AND result=?
         AND NOT EXISTS(SELECT 1 FROM online_games WHERE game_id=games.id) ORDER BY id LIMIT 2",
    )
    .bind(key.kind())
    .bind(&key.white)
    .bind(&key.black)
    .bind(&key.date)
    .bind(&key.root)
    .bind(&key.moves)
    .bind(&key.result)
    .fetch_all(&mut *db)
    .await?;
    if let [(id, context)] = candidates.as_slice() {
        let other = serde_json::from_str(context).map_err(|e| Error::Decode(Box::new(e)))?;
        if key.can_merge(&other) {
            return Ok((*id, Decision::Duplicate));
        }
    }
    let conflict = candidates.first().map(|(id, _)| *id);
    let id = insert_game(db, &key, conflict).await?;
    Ok((
        id,
        conflict.map_or(Decision::Created, |candidate| Decision::Ambiguous {
            candidate,
        }),
    ))
}

pub(crate) async fn insert_game(
    db: &mut Db,
    key: &Identity,
    conflict: Option<i64>,
) -> Result<i64, Error> {
    Ok(query(
        "INSERT INTO games(kind,white,black,played_on,root_fen,moves,result,context,ambiguous_with)
        VALUES(?,?,?,?,?,?,?,?,?)",
    )
    .bind(key.kind())
    .bind(&key.white)
    .bind(&key.black)
    .bind(&key.date)
    .bind(&key.root)
    .bind(&key.moves)
    .bind(&key.result)
    .bind(serde_json::json!(key.context).to_string())
    .bind(conflict)
    .execute(db)
    .await?
    .last_insert_rowid())
}

async fn position(db: &mut Db, fen: &str) -> Result<i64, Error> {
    let lookup = digest(fen);
    query("INSERT INTO positions(lookup,fen) VALUES(?,?) ON CONFLICT(lookup,fen) DO NOTHING")
        .bind(&lookup)
        .bind(fen)
        .execute(&mut *db)
        .await?;
    query_scalar("SELECT id FROM positions WHERE lookup=? AND fen=?")
        .bind(lookup)
        .bind(fen)
        .fetch_one(db)
        .await
}

async fn insert_nodes(db: &mut Db, record: i64, game: &Game) -> Result<(), Error> {
    let mut ids = Vec::with_capacity(game.nodes.len());
    let mut branches = vec![0_i64; game.nodes.len()];
    for node in &game.nodes {
        for (order, &child) in node.children.iter().enumerate() {
            branches[child] = order as i64;
        }
        let parent: Option<i64> = node.parent.map(|index| ids[index]);
        let position_id = position(db, &node.position.fen()).await?;
        let id = query(
            "INSERT INTO nodes(record_id,parent,branch,ply,position_id,uci,san,comments,nags)
            VALUES(?,?,?,?,?,?,?,?,?)",
        )
        .bind(record)
        .bind(parent)
        .bind(branches[ids.len()])
        .bind(node.ply as i64)
        .bind(position_id)
        .bind(node.played.as_ref().map(|m| &m.uci))
        .bind(node.played.as_ref().map(|m| &m.san))
        .bind(serde_json::json!(node.comments).to_string())
        .bind(&node.nags)
        .execute(&mut *db)
        .await?
        .last_insert_rowid();
        ids.push(id);
    }
    Ok(())
}
