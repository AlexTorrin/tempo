use crate::{Library, store};
use memory::{
    Change, Entry, MemoryStore, Note, Origin, Page, Persona, Scope, Source, Tone, valid_text,
};
use sqlx::{Error, Row, SqliteConnection as Db, query, query_scalar, sqlite::SqliteRow};

fn invalid() -> Error {
    Error::InvalidArgument("invalid memory request".into())
}

async fn resolve(db: &mut Db, source: Option<Source>) -> Result<Option<i64>, Error> {
    let Some(s) = source else { return Ok(None) };
    query_scalar(
        "SELECT n.id FROM nodes n JOIN records r ON r.id=n.record_id
                  WHERE r.game_id=? AND r.id=? AND n.id=?",
    )
    .bind(s.game)
    .bind(s.record)
    .bind(s.node)
    .fetch_one(db)
    .await
    .map(Some)
}

pub(crate) async fn persona(db: &mut Db) -> Result<Persona, Error> {
    let (tone, prompt): (String, String) =
        sqlx::query_as("SELECT tone,prompt FROM coach_persona WHERE id=1")
            .fetch_one(db)
            .await?;
    let tone = match tone.as_str() {
        "friendly" => Tone::Friendly,
        "strict" => Tone::Strict,
        "socratic" => Tone::Socratic,
        "adaptive" => Tone::Adaptive,
        _ => return Err(invalid()),
    };
    let value = Persona { tone, prompt };
    value.valid().then_some(value).ok_or_else(invalid)
}

pub(crate) fn label(tone: Tone) -> &'static str {
    match tone {
        Tone::Friendly => "friendly",
        Tone::Strict => "strict",
        Tone::Socratic => "socratic",
        Tone::Adaptive => "adaptive",
    }
}

async fn page(
    db: &mut Db,
    scope: Scope,
    source: Option<Source>,
    phrase: Option<&str>,
    offset: u32,
) -> Result<Page, Error> {
    let phrase = match phrase {
        None => None,
        Some(s) if valid_text(s, 256) => Some(format!("\"{}\"", s.replace('"', "\"\""))),
        _ => return Err(invalid()),
    };
    let revision = store::summary(db).await?.revision;
    let node = resolve(db, source).await?;
    let rows = query(
        "SELECT m.*,n.record_id,r.game_id,
                (kind='pattern' AND reviewed < unixepoch('now','-90 days')) AS stale
         FROM memories m LEFT JOIN nodes n ON m.node=n.id
         LEFT JOIN records r ON r.id=n.record_id
         WHERE scope=?1 AND (?2 IS NULL OR node=?2)
         AND (?3 IS NULL OR m.id IN
             (SELECT rowid FROM memory_search WHERE memory_search MATCH ?3))
         ORDER BY stale,reviewed DESC,m.id DESC LIMIT 51 OFFSET ?4",
    )
    .bind(scope as i64)
    .bind(node)
    .bind(phrase)
    .bind(offset)
    .fetch_all(&mut *db)
    .await?;
    let more = rows.len() > 50;
    let mut entries = Vec::new();
    for row in rows.into_iter().take(50) {
        entries.push(entry(db, scope, row).await?);
    }
    Ok(Page {
        revision,
        entries,
        more,
    })
}

impl MemoryStore for Library {
    type Error = Error;

    async fn inspect(
        &self,
        scope: Scope,
        phrase: Option<&str>,
        offset: u32,
    ) -> Result<(Page, Persona), Error> {
        let mut tx = self.0.begin().await?;
        let notes = page(&mut tx, scope, None, phrase, offset).await?;
        let style = persona(&mut tx).await?;
        tx.commit().await?;
        Ok((notes, style))
    }

    async fn set_persona(&self, revision: i64, style: Persona) -> Result<bool, Error> {
        if !style.valid() {
            return Err(invalid());
        }
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        if store::summary(&mut tx).await?.revision != revision {
            tx.rollback().await?;
            return Ok(false);
        }
        query("UPDATE coach_persona SET tone=?,prompt=? WHERE id=1 RETURNING id")
            .bind(label(style.tone))
            .bind(style.prompt)
            .fetch_one(&mut *tx)
            .await?;
        query("UPDATE collection_state SET revision=revision+1 WHERE id=1")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn recall(
        &self,
        scope: Scope,
        source: Option<Source>,
        phrase: Option<&str>,
    ) -> Result<Page, Error> {
        let mut tx = self.0.begin().await?;
        let notes = page(&mut tx, scope, source, phrase, 0).await?;
        tx.commit().await?;
        Ok(notes)
    }

    async fn change(&self, revision: i64, change: Change) -> Result<Option<i64>, Error> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        if store::summary(&mut tx).await?.revision != revision {
            tx.rollback().await?;
            return Ok(None);
        }
        let id = match change {
            Change::Add(note) => insert(&mut tx, note).await?,
            Change::Correct(id, text) if valid_text(&text, 4096) => {
                query("UPDATE memories SET body=?,kind='player',sample=NULL,exceptions=NULL,
                       confidence=NULL,reviewed=unixepoch() WHERE id=? AND kind<>'summary' RETURNING id")
                    .bind(text).bind(id).fetch_one(&mut *tx).await?;
                invalidate(&mut tx, id, false).await?;
                id
            }
            Change::Forget(id) => {
                invalidate(&mut tx, id, true).await?;
                id
            }
            _ => return Err(invalid()),
        };
        query("INSERT INTO memory_search(rowid,body) SELECT id,body FROM memories WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        query("UPDATE collection_state SET revision=revision+1 WHERE id=1")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(id))
    }
}

async fn entry(db: &mut Db, scope: Scope, row: SqliteRow) -> Result<Entry, Error> {
    let id = row.try_get("id")?;
    let source = match row.try_get("node")? {
        Some(node) => Some(Source {
            game: row.try_get("game_id")?,
            record: row.try_get("record_id")?,
            node,
        }),
        None => None,
    };
    let origin = match row.try_get("kind")? {
        "player" => Origin::Player,
        "pattern" => Origin::Pattern {
            sample: row.try_get("sample")?,
            counterexamples: row.try_get("exceptions")?,
            confidence_percent: row.try_get("confidence")?,
        },
        "summary" => Origin::Summary(
            query_scalar("SELECT input FROM memory_inputs WHERE summary=? ORDER BY input")
                .bind(id)
                .fetch_all(db)
                .await?,
        ),
        _ => return Err(invalid()),
    };
    let note = Note {
        scope,
        source,
        text: row.try_get("body")?,
        origin,
    };
    if !note.valid() {
        return Err(invalid());
    }
    Ok(Entry {
        id,
        note,
        reviewed_utc: row.try_get("reviewed")?,
        stale: row.try_get("stale")?,
    })
}

pub(crate) async fn insert(db: &mut Db, note: Note) -> Result<i64, Error> {
    if !note.valid() {
        return Err(invalid());
    }
    let node = resolve(db, note.source).await?;
    let (kind, sample, exceptions, confidence) = match note.origin {
        Origin::Pattern {
            sample,
            counterexamples,
            confidence_percent,
        } => (
            "pattern",
            Some(sample),
            Some(counterexamples),
            Some(confidence_percent),
        ),
        Origin::Player => ("player", None, None, None),
        Origin::Summary(_) => ("summary", None, None, None),
    };
    let id = query(
        "INSERT INTO memories(scope,node,body,kind,sample,exceptions,confidence)
                    VALUES(?,?,?,?,?,?,?)",
    )
    .bind(note.scope as i64)
    .bind(node)
    .bind(note.text)
    .bind(kind)
    .bind(sample)
    .bind(exceptions)
    .bind(confidence)
    .execute(&mut *db)
    .await?
    .last_insert_rowid();
    if let Origin::Summary(inputs) = note.origin {
        for input in inputs {
            query("INSERT INTO memory_inputs(summary,input) VALUES(?,?)")
                .bind(id)
                .bind(input)
                .execute(&mut *db)
                .await?;
        }
    }
    Ok(id)
}

async fn invalidate(db: &mut Db, id: i64, forget: bool) -> Result<(), Error> {
    // Materialize the complete closure before cascading foreign keys remove edges.
    let removed = query_scalar::<_, i64>(
        "WITH RECURSIVE affected(id) AS (
            SELECT ?1 UNION SELECT summary FROM memory_inputs JOIN affected ON input=affected.id
         ) DELETE FROM memories WHERE id IN (SELECT id FROM affected)
           AND (?2 OR id<>?1) RETURNING id",
    )
    .bind(id)
    .bind(forget)
    .fetch_all(&mut *db)
    .await?;
    if forget && removed.is_empty() {
        return Err(invalid());
    }
    for key in removed.into_iter().chain((!forget).then_some(id)) {
        query("DELETE FROM memory_search WHERE rowid=?")
            .bind(key)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}
