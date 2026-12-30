pub(crate) mod durable;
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
    pub checkpoint: Option<i64>,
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
    san: String,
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

async fn runs(db: &mut SqliteConnection, edge: &Edge) -> Result<Replay, Error> {
    replay_runs(
        db,
        [edge.root_run, edge.constrained_run, edge.resulting_run],
    )
    .await
}

async fn replay_runs(db: &mut SqliteConnection, ids: [Option<i64>; 3]) -> Result<Replay, Error> {
    let mut rows = vec![];
    for id in ids.into_iter().flatten() {
        rows.push(crate::cache::checked_row(db, id).await?);
    }
    Replay::new(rows)
}

fn verify(edge: &Edge, result: &Review) -> Result<(), Error> {
    if Some(result.root.id) != edge.root_run
        || result.constrained.as_ref().map(|r| r.id) != edge.constrained_run
        || result.resulting.as_ref().map(|r| r.id) != edge.resulting_run
    {
        return Err(Error::Storage);
    }
    Ok(())
}

async fn load(
    db: &mut SqliteConnection,
    edge: &Edge,
    line: &GameLine,
) -> Result<Option<Review>, Error> {
    let Some(budget) = edge.budget else {
        return Ok(None);
    };
    let result = analysis::replay(
        line.clone(),
        budget as u64,
        &edge.uci,
        runs(db, edge).await?,
    )
    .await?;
    verify(edge, &result)?;
    Ok(Some(result))
}

async fn mainline(
    db: &mut SqliteConnection,
    record: i64,
) -> Result<(PositionSnapshot, i64, Vec<Edge>), Error> {
    let (root, generation): (String, i64) = query_as(
        "SELECT p.fen,g.generation FROM nodes n JOIN positions p ON p.id=n.position_id
             CROSS JOIN review_generation g WHERE n.record_id=? AND n.parent IS NULL",
    )
    .bind(record)
    .fetch_one(&mut *db)
    .await
    .map_err(storage)?;
    let root = PositionSnapshot::from_fen(&root).map_err(|_| Error::Storage)?;
    let edges: Vec<Edge> = query_as(
        "WITH RECURSIVE path(id,depth) AS (
                SELECT id,0 FROM nodes WHERE record_id=? AND parent IS NULL
                UNION ALL SELECT n.id,path.depth+1 FROM path JOIN nodes n ON n.parent=path.id
                WHERE n.record_id=? AND n.branch=0 AND path.depth<10000
             )
             SELECT n.parent before_node,n.id after_node,n.uci,n.san,p.fen,
                    r.id checkpoint,r.budget,r.root_run,r.constrained_run,r.resulting_run
             FROM path JOIN nodes n ON n.id=path.id JOIN positions p ON p.id=n.position_id
             LEFT JOIN move_reviews r ON r.id=(
                SELECT max(id) FROM move_reviews WHERE after_node=n.id AND classifier=?)
             WHERE n.parent IS NOT NULL ORDER BY path.depth",
    )
    .bind(record)
    .bind(record)
    .bind(CLASSIFIER)
    .fetch_all(db)
    .await
    .map_err(storage)?;
    Ok((root, generation, edges))
}

fn advance(line: &mut GameLine, edge: &Edge) -> Result<(), Error> {
    let played = line.play_uci(&edge.uci).map_err(|_| Error::Storage)?;
    if played.san != edge.san || line.current().fen() != edge.fen {
        return Err(Error::Storage);
    }
    Ok(())
}

impl Library {
    /// Compare a reviewed source ply without navigating the open board.
    pub async fn position_diff(
        &self,
        revision: i64,
        record: i64,
        after: i64,
        checkpoint: i64,
    ) -> Result<analysis::Explanation, Error> {
        Ok(self
            .lesson(revision, record, after, checkpoint)
            .await?
            .source)
    }

    /// Resolve the question without revealing the source move or its analysis.
    pub async fn lesson(
        &self,
        revision: i64,
        record: i64,
        after: i64,
        checkpoint: i64,
    ) -> Result<Lesson<'_>, Error> {
        let mut tx = self.0.begin().await.map_err(storage)?;
        let current: bool = query_scalar(
            "SELECT EXISTS(SELECT 1 FROM workspace WHERE id=1 AND revision=? AND record_id=?)",
        )
        .bind(revision)
        .bind(record)
        .fetch_one(&mut *tx)
        .await
        .map_err(storage)?;
        if !current {
            return Err(Error::Busy);
        }
        let (root, generation, edges) = mainline(&mut tx, record).await?;
        let index = edges
            .iter()
            .position(|edge| edge.after_node == after)
            .ok_or(Error::Candidates)?;
        let edge = &edges[index];
        if edge.checkpoint != Some(checkpoint) {
            return Err(Error::Busy);
        }
        let mut line = GameLine::new(root);
        for previous in &edges[..index] {
            advance(&mut line, previous)?;
        }
        let node = edge.before_node.try_into().map_err(|_| Error::Storage)?;
        let source = analysis::explain_replay(
            node,
            &line,
            edge.budget.ok_or(Error::Storage)? as u64,
            &edge.uci,
            runs(&mut tx, edge).await?,
        )
        .await?;
        verify(edge, &source.review)?;
        advance(&mut line.clone(), edge)?;
        tx.commit().await.map_err(storage)?;
        Ok(Lesson {
            library: self,
            revision,
            record,
            after,
            checkpoint,
            generation,
            node,
            line,
            source,
        })
    }

    pub async fn review_report(&self, record: i64) -> Result<Report, Error> {
        let mut tx = self.0.begin().await.map_err(storage)?;
        let (root, generation, edges) = mainline(&mut tx, record).await?;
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
            advance(&mut line, &edge)?;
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
        verify_profile(&mut tx, result).await?;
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

// A queue from a different profile may have allocated the same IDs.
async fn verify_profile(db: &mut SqliteConnection, result: &Review) -> Result<(), Error> {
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
            .fetch_one(&mut *db)
            .await
            .map_err(storage)?;
        if digest != checksum(run.compatibility(), &value) {
            return Err(Error::Storage);
        }
    }
    Ok(())
}

pub struct Lesson<'a> {
    library: &'a Library,
    revision: i64,
    record: i64,
    after: i64,
    checkpoint: i64,
    generation: i64,
    node: u64,
    line: GameLine,
    source: analysis::Explanation,
}

pub struct LessonFeedback<'a> {
    pub source: &'a analysis::Explanation,
    pub attempt: analysis::Explanation,
}

impl Lesson<'_> {
    pub fn position(&self) -> &PositionSnapshot {
        self.line.current()
    }

    async fn check_current(&self, db: &mut SqliteConnection) -> Result<(), Error> {
        let current: bool = query_scalar(
            "SELECT EXISTS(SELECT 1 FROM workspace w CROSS JOIN review_generation g
             WHERE w.id=1 AND w.revision=? AND w.record_id=? AND g.generation=?
             AND (SELECT max(id) FROM move_reviews WHERE after_node=? AND classifier=?)=?)",
        )
        .bind(self.revision)
        .bind(self.record)
        .bind(self.generation)
        .bind(self.after)
        .bind(CLASSIFIER)
        .bind(self.checkpoint)
        .fetch_one(db)
        .await
        .map_err(storage)?;
        current.then_some(()).ok_or(Error::Busy)
    }

    /// No workspace or review writes. Retry is safe after cancellation.
    pub async fn assess(
        &self,
        queue: &Queue,
        uci: &str,
        cancel: &CancellationToken,
    ) -> Result<LessonFeedback<'_>, Error> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let root = &self.source.review.root;
        let settings = root.evidence.engine.settings;
        if !queue.matches_run(root, settings) {
            return Err(Error::Executable);
        }
        {
            let mut db = self.library.0.acquire().await.map_err(storage)?;
            self.check_current(&mut db).await?;
        }
        let request = Request {
            line: self.line.clone(),
            nodes: self.source.review.budget(),
            settings,
            ..Request::default()
        };
        let attempt = analysis::explain(
            self.node,
            queue,
            Priority::Interactive,
            request,
            uci,
            cancel,
        )
        .await?;
        if attempt.review.root.id != root.id || attempt.review.root.evidence != root.evidence {
            return Err(Error::Busy);
        }
        let mut tx = self.library.0.begin().await.map_err(storage)?;
        self.check_current(&mut tx).await?;
        verify_profile(&mut tx, &self.source.review).await?;
        verify_profile(&mut tx, &attempt.review).await?;
        tx.commit().await.map_err(storage)?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(LessonFeedback {
            source: &self.source,
            attempt,
        })
    }
}
