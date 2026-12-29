use crate::{Library, Summary};
use game_library::{Entry, LibraryReader, PAGE_SIZE, Page, Search};
use sqlx::{Error, Row, SqliteConnection};

async fn page(db: &mut SqliteConnection, search: &Search) -> Result<Page, Error> {
    let rows = sqlx::query(
        "SELECT g.id,g.kind,g.result,g.ambiguous_with,
         coalesce(json_extract(r.tags,'$.White'),'') AS white,
         coalesce(json_extract(r.tags,'$.Black'),'') AS black,
         coalesce(json_extract(r.tags,'$.Date'),'') AS date
         FROM games g JOIN records r ON r.id=(
           SELECT min(id) FROM records WHERE game_id=g.id)
         WHERE (? IS NULL OR g.id < ?) AND (? IS NULL OR g.kind=?)
         AND (? IS NULL OR g.result=?)
         AND (?='' OR instr(g.white,?)>0 OR instr(g.black,?)>0)
         ORDER BY g.id DESC LIMIT ?",
    )
    .bind(search.before())
    .bind(search.before())
    .bind(search.kind())
    .bind(search.kind())
    .bind(search.result())
    .bind(search.result())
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
    Ok(Page { entries, next })
}

fn display(value: String) -> String {
    if value.chars().count() > 256 {
        value.chars().take(256).chain(['…']).collect()
    } else {
        value
    }
}

impl Library {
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
