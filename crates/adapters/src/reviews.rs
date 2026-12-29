use crate::{Library, cache::checksum};
use analysis::{CLASSIFIER, Coverage, Pass, Review};
use chess_core::{GameLine, PositionSnapshot};
use engine::{CancellationToken, Error, Priority, Queue, Replay, Request, Settings};
use sqlx::{SqliteConnection, query, query_as, query_scalar};

#[derive(Debug)]
pub struct Ply {
    pub before: i64,
    pub after: i64,
    pub uci: String,
    pub white: bool,
    pub review: Option<Review>,
    checkpoint: Option<i64>,
}

#[derive(Debug)]
pub struct Report {
    pub plies: Vec<Ply>,
    pub white: Coverage,
    pub black: Coverage,
    root: PositionSnapshot,
    generation: i64,
}

#[derive(sqlx::FromRow)]
struct Edge {
    before_node: i64,
    after_node: i64,
    uci: String,
    fen: String,
    checkpoint: Option<i64>,
    budget: Option<i64>,
    root_run: Option<i64>,
    constrained_run: Option<i64>,
    resulting_run: Option<i64>,
}

fn storage(_: sqlx::Error) -> Error {
    Error::Storage
}

async fn load(
    db: &mut SqliteConnection,
    edge: &Edge,
    line: &GameLine,
) -> Result<Option<Review>, Error> {
    let Some(budget) = edge.budget else {
        return Ok(None);
    };
    let mut rows = vec![];
    for id in [edge.root_run, edge.constrained_run, edge.resulting_run]
        .into_iter()
        .flatten()
    {
        let (key, value, digest): (String, String, Vec<u8>) =
            query_as("SELECT compatibility,evidence,checksum FROM engine_runs WHERE id=?")
                .bind(id)
                .fetch_one(&mut *db)
                .await
                .map_err(storage)?;
        if checksum(&key, &value) != digest {
            return Err(Error::Storage);
        }
        rows.push((id, key, value));
    }
    let result =
        analysis::replay(line.clone(), budget as u64, &edge.uci, Replay::new(rows)?).await?;
    if result.constrained.as_ref().map(|r| r.id) != edge.constrained_run
        || result.resulting.as_ref().map(|r| r.id) != edge.resulting_run
    {
        return Err(Error::Storage);
    }
    Ok(Some(result))
}

impl Library {
    pub async fn review_report(&self, record: i64) -> Result<Report, Error> {
        let mut tx = self.0.begin().await.map_err(storage)?;
        let (root, generation): (String, i64) = query_as(
            "SELECT p.fen,g.generation FROM nodes n JOIN positions p ON p.id=n.position_id
             CROSS JOIN review_generation g WHERE n.record_id=? AND n.parent IS NULL",
        )
        .bind(record)
        .fetch_one(&mut *tx)
        .await
        .map_err(storage)?;
        let root = PositionSnapshot::from_fen(&root).map_err(|_| Error::Storage)?;
        let edges: Vec<Edge> = query_as(
            "WITH RECURSIVE path(id) AS (
                SELECT id FROM nodes WHERE record_id=? AND parent IS NULL
                UNION ALL SELECT n.id FROM path JOIN nodes n ON n.parent=path.id
                WHERE n.record_id=? AND n.branch=0 AND n.ply<=10000
             )
             SELECT n.parent before_node,n.id after_node,n.uci,p.fen,
                    r.id checkpoint,r.budget,r.root_run,r.constrained_run,r.resulting_run
             FROM path JOIN nodes n ON n.id=path.id JOIN positions p ON p.id=n.position_id
             LEFT JOIN move_reviews r ON r.id=(
                SELECT max(id) FROM move_reviews WHERE after_node=n.id AND classifier=?)
             WHERE n.parent IS NOT NULL ORDER BY n.ply",
        )
        .bind(record)
        .bind(record)
        .bind(CLASSIFIER)
        .fetch_all(&mut *tx)
        .await
        .map_err(storage)?;
        let mut report = Report {
            plies: vec![],
            white: Coverage::default(),
            black: Coverage::default(),
            root,
            generation,
        };
        let mut line = GameLine::new(report.root.clone());
        for edge in edges {
            let white = line.current().white_to_move();
            let review = load(&mut tx, &edge, &line).await?;
            line.play_uci(&edge.uci).map_err(|_| Error::Storage)?;
            if line.current().fen() != edge.fen {
                return Err(Error::Storage);
            }
            let side = if white {
                &mut report.white
            } else {
                &mut report.black
            };
            side.count(review.as_ref());
            report.plies.push(Ply {
                before: edge.before_node,
                after: edge.after_node,
                uci: edge.uci,
                white,
                review,
                checkpoint: edge.checkpoint,
            });
        }
        tx.commit().await.map_err(storage)?;
        Ok(report)
    }

    /// Checkpoint each complete comparison without holding a lock during search.
    pub async fn review_pass(
        &self,
        record: i64,
        queue: &Queue,
        pass: Pass,
        settings: Settings,
        nodes: u64,
        cancel: &CancellationToken,
    ) -> Result<usize, Error> {
        if !(1..=100_000_000).contains(&nodes) {
            return Err(Error::Limits);
        }
        let report = self.review_report(record).await?;
        let refresh = matches!(pass, Pass::Refresh { .. });
        let priority = if refresh {
            Priority::Interactive
        } else {
            Priority::Background
        };
        let mut line = GameLine::new(report.root);
        let mut completed = 0;
        for ply in report.plies {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let previous = ply
                .review
                .as_ref()
                .filter(|r| queue.matches_run(&r.root, settings));
            if pass.selects(ply.after, previous, nodes) {
                let request = Request {
                    line: line.clone(),
                    nodes,
                    settings,
                    refresh,
                    candidates: vec![],
                };
                let result = analysis::review(queue, priority, request, &ply.uci, cancel).await?;
                self.checkpoint(record, report.generation, &ply, &result, cancel)
                    .await?;
                completed += 1;
            }
            line.play_uci(&ply.uci).map_err(|_| Error::Storage)?;
        }
        if refresh && completed == 0 {
            return Err(Error::Candidates);
        }
        Ok(completed)
    }

    async fn checkpoint(
        &self,
        record: i64,
        generation: i64,
        ply: &Ply,
        result: &Review,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let mut tx = self
            .0
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(storage)?;
        // A queue from a different profile may have allocated the same IDs.
        for run in [
            Some(&result.root),
            result.constrained.as_ref(),
            result.resulting.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            let value = serde_json::to_string(&run.evidence).map_err(|_| Error::Storage)?;
            let digest: Vec<u8> = query_scalar("SELECT checksum FROM engine_runs WHERE id=?")
                .bind(run.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(storage)?;
            if digest != checksum(run.compatibility(), &value) {
                return Err(Error::Storage);
            }
        }
        let inserted = query(
            "INSERT INTO move_reviews(record_id,before_node,after_node,classifier,budget,
                root_run,constrained_run,resulting_run)
             SELECT ?,?,?,?,?,?,?,? FROM review_generation WHERE generation=?
             AND (SELECT max(id) FROM move_reviews WHERE after_node=? AND classifier=?) IS ?",
        )
        .bind(record)
        .bind(ply.before)
        .bind(ply.after)
        .bind(CLASSIFIER)
        .bind(result.budget() as i64)
        .bind(result.root.id)
        .bind(result.constrained.as_ref().map(|r| r.id))
        .bind(result.resulting.as_ref().map(|r| r.id))
        .bind(generation)
        .bind(ply.after)
        .bind(CLASSIFIER)
        .bind(ply.checkpoint)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        if inserted.rows_affected() != 1 {
            return Err(Error::Busy);
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        tx.commit().await.map_err(storage)
    }
}
