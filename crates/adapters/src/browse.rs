use crate::{Library, Summary};
use game_library::{Collection, Entry, LibraryReader, MAX_COLLECTIONS, PAGE_SIZE, Page, Search};
use sqlx::{Error, Row, SqliteConnection};

async fn page(db: &mut SqliteConnection, search: &Search) -> Result<Page, Error> {
    let collections = sqlx::query_scalar("SELECT DISTINCT name FROM memberships ORDER BY name")
        .fetch_all(&mut *db)
        .await?;
    let filter = search.collection.as_ref().map(Collection::name);
    let rows = sqlx::query(
        "SELECT g.id,g.kind,g.result,g.ambiguous_with,
         (SELECT json_group_array(name ORDER BY name) FROM memberships WHERE game_id=g.id) AS collections,
         coalesce(json_extract(r.tags,'$.White'),'') AS white,
         coalesce(json_extract(r.tags,'$.Black'),'') AS black,
         coalesce(json_extract(r.tags,'$.Date'),'') AS date
         FROM games g JOIN records r ON r.id=(
           SELECT min(id) FROM records WHERE game_id=g.id)
         WHERE (? IS NULL OR g.id < ?) AND (? IS NULL OR g.kind=?)
         AND (? IS NULL OR g.result=?)
         AND (? IS NULL OR EXISTS(SELECT 1 FROM memberships WHERE game_id=g.id AND name=?))
         AND (?='' OR instr(g.white,?)>0 OR instr(g.black,?)>0)
         ORDER BY g.id DESC LIMIT ?",
    )
    .bind(search.before())
    .bind(search.before())
    .bind(search.kind())
    .bind(search.kind())
    .bind(search.result())
    .bind(search.result())
    .bind(filter)
    .bind(filter)
    .bind(search.player())
    .bind(search.player())
    .bind(search.player())
    .bind((PAGE_SIZE + 1) as i64)
    .fetch_all(db)
    .await?;
    let more = rows.len() > PAGE_SIZE;
    let entries = rows
        .into_iter()
        .take(PAGE_SIZE)
        .map(|row| {
            Ok(Entry {
                collections: serde_json::from_str(row.try_get("collections")?)
                    .map_err(|e| Error::Decode(Box::new(e)))?,
                id: row.try_get("id")?,
                study: row.try_get::<String, _>("kind")? == "study",
                white: display(row.try_get("white")?),
                black: display(row.try_get("black")?),
                date: display(row.try_get("date")?),
                result: row.try_get("result")?,
                ambiguous: row.try_get::<Option<i64>, _>("ambiguous_with")?.is_some(),
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let next = if more {
        entries.last().map(|e| e.id)
    } else {
        None
    };
    Ok(Page {
        entries,
        next,
        collections,
    })
}

fn display(value: String) -> String {
    if value.chars().count() > 256 {
        value.chars().take(256).chain(['…']).collect()
    } else {
        value
    }
}

impl Library {
    /// Collections exist while they have members. Changes share the import revision.
    pub async fn collect(
        &self,
        expected: i64,
        game: i64,
        collection: &Collection,
        add: bool,
    ) -> Result<bool, Error> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        if crate::store::summary(&mut tx).await?.revision != expected {
            return Ok(false);
        }
        let name = collection.name();
        let changed = if add {
            sqlx::query(
                "INSERT INTO memberships(name,game_id)
                SELECT ?,id FROM games WHERE id=? AND
                (EXISTS(SELECT 1 FROM memberships WHERE name=?) OR
                 (SELECT count(DISTINCT name) FROM memberships) < ?)
                ON CONFLICT DO NOTHING",
            )
            .bind(name)
            .bind(game)
            .bind(name)
            .bind(MAX_COLLECTIONS as i64)
            .execute(&mut *tx)
            .await?
        } else {
            sqlx::query("DELETE FROM memberships WHERE name=? AND game_id=?")
                .bind(name)
                .bind(game)
                .execute(&mut *tx)
                .await?
        };
        if changed.rows_affected() != 1 {
            return Ok(false);
        }
        sqlx::query("UPDATE collection_state SET revision=revision+1 WHERE id=1")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Counts, revision and entries share one SQLite read snapshot.
    pub async fn browse(&self, search: &Search) -> Result<(Summary, Page), Error> {
        let mut tx = self.0.begin().await?;
        let summary = crate::store::summary(&mut tx).await?;
        let page = page(&mut tx, search).await?;
        tx.commit().await?;
        Ok((summary, page))
    }
}

impl LibraryReader for Library {
    type Error = Error;

    async fn search(&self, search: &Search) -> Result<Page, Error> {
        Ok(self.browse(search).await?.1)
    }
}
