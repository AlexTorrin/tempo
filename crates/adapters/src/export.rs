use crate::Library;
use game_library::{ExportNode, MAX_NODES, export_pgn, restore_line_comments};
use sqlx::{Error, Row};
use std::collections::HashMap;

impl Library {
    /// Validate the open source and read both trees in the same snapshot.
    pub async fn export(
        &self,
        record: i64,
        revision: i64,
        comments: bool,
    ) -> Result<Option<String>, Error> {
        let mut tx = self.0.begin().await?;
        let header: Option<(String, String, String, Option<Vec<u8>>)> = sqlx::query_as(
            "SELECT r.tags,g.root_fen,g.result,
             CASE WHEN ? AND i.format='pgn' THEN substr(i.raw,r.byte_start+1,r.byte_len) END
             FROM workspace w JOIN records r ON r.id=w.record_id JOIN imports i ON i.id=r.import_id
              JOIN games g ON g.id=r.game_id WHERE w.revision=? AND r.id=? AND NOT w.default_board",
        )
        .bind(comments)
        .bind(revision)
        .bind(record)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((tags, fen, result, raw)) = header else {
            return Ok(None);
        };
        let rows = sqlx::query(
            "SELECT 0 AS trial,id,parent AS source_parent,NULL AS review_parent,san,comments,nags
             FROM nodes WHERE record_id=?
             UNION ALL
             SELECT 1,id,source_parent,review_parent,san,'[]',x'' FROM review_nodes WHERE record_id=?
             ORDER BY trial,id LIMIT ?")
            .bind(record).bind(record).bind(MAX_NODES as i64+2).fetch_all(&mut *tx).await?;
        tx.commit().await?;
        let mut ids = HashMap::new();
        let mut nodes = Vec::with_capacity(rows.len());
        for row in rows {
            let source: Option<i64> = row.try_get("source_parent")?;
            let review: Option<i64> = row.try_get("review_parent")?;
            let trial: bool = row.try_get("trial")?;
            let parent = source
                .or(review)
                .map(|id| {
                    ids.get(&(review.is_some(), id))
                        .copied()
                        .ok_or(Error::RowNotFound)
                })
                .transpose()?;
            ids.insert((trial, row.try_get::<i64, _>("id")?), nodes.len());
            let mut comments: Vec<String> = serde_json::from_str(row.try_get("comments")?)
                .map_err(|e| Error::Decode(Box::new(e)))?;
            if trial {
                comments.push("Tempo hypothesis".into());
            }
            nodes.push(ExportNode {
                parent,
                trial,
                san: row.try_get("san")?,
                comments,
                nags: row.try_get("nags")?,
            });
        }
        if let Some(raw) = raw
            && restore_line_comments(&raw, &mut nodes).is_none()
        {
            return Ok(None);
        }
        let tags = serde_json::from_str(&tags).map_err(|e| Error::Decode(Box::new(e)))?;
        Ok(export_pgn(tags, &fen, &result, &nodes, comments))
    }
}
