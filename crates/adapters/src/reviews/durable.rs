use super::{Lesson, LessonFeedback, Library, replay_runs, storage, verify_profile};
use chess_core::PositionSnapshot;
use engine::{CancellationToken, Error, Queue};
use sqlx::{Sqlite, SqliteConnection as Db, Transaction, query, query_as, query_scalar};

#[derive(Debug, PartialEq, Eq)]
pub enum LessonHint<'a> {
    Hidden,
    Origin(&'a str),
    Move(&'a str),
}

/// Bound to the board revision and restore generation used to open it.
pub struct Wait<'a> {
    lesson: Lesson<'a>,
    branch: i64,
    id: i64,
    hints: i64,
}

async fn commit(mut tx: Transaction<'_, Sqlite>, cancel: &CancellationToken) -> Result<(), Error> {
    query("UPDATE collection_state SET revision=revision+1 WHERE id=1")
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    tx.commit().await.map_err(storage)
}

impl<'a> Lesson<'a> {
    /// Explicitly replace any prior exercise on this branch.
    pub async fn start_wait(self, branch: i64, library_revision: i64) -> Result<Wait<'a>, Error> {
        let mut tx = self
            .library
            .0
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(storage)?;
        self.check_current(&mut tx).await?;
        if crate::store::summary(&mut tx)
            .await
            .map_err(storage)?
            .revision
            != library_revision
        {
            return Err(Error::Busy);
        }
        query("UPDATE lesson_waits SET closed=1 WHERE branch=? AND closed=0")
            .bind(branch)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        let id = query_scalar(
            "INSERT INTO lesson_waits(branch,turn,checkpoint)
             SELECT id,head,? FROM dialogue_sessions WHERE id=? RETURNING id",
        )
        .bind(self.checkpoint)
        .bind(branch)
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage)?
        .ok_or(Error::Busy)?;
        let wait = Wait {
            lesson: self,
            branch,
            id,
            hints: 0,
        };
        wait.check(&mut tx).await?;
        commit(tx, &CancellationToken::new()).await?;
        Ok(wait)
    }
}

impl Library {
    /// Resume the dialogue first if another board is open.
    pub async fn resume_wait(&self, branch: i64, board: i64) -> Result<Option<Wait<'_>>, Error> {
        let row: Option<(i64, i64, i64, i64, i64)> = query_as(
            "SELECT l.id,l.hints,r.record_id,r.after_node,r.id FROM lesson_waits l
             JOIN move_reviews r ON r.id=l.checkpoint WHERE l.branch=? AND l.closed=0",
        )
        .bind(branch)
        .fetch_optional(&self.0)
        .await
        .map_err(storage)?;
        let Some((id, hints, record, after, checkpoint)) = row else {
            return Ok(None);
        };
        let lesson = self.lesson(board, record, after, checkpoint).await?;
        let wait = Wait {
            lesson,
            branch,
            id,
            hints,
        };
        let mut tx = self.0.begin().await.map_err(storage)?;
        wait.check(&mut tx).await?;
        tx.commit().await.map_err(storage)?;
        Ok(Some(wait))
    }
}

impl Wait<'_> {
    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn board_revision(&self) -> i64 {
        self.lesson.revision
    }

    /// Player-authored teaching note, not an engine conclusion. Exact retries
    /// at the same supporting position reuse the existing note.
    pub async fn save_takeaway(&self, revision: i64, text: &str) -> Result<i64, Error> {
        use memory::{Note, Origin, Scope, Source};
        if !memory::valid_text(text, 4096) {
            return Err(Error::Candidates);
        }
        let mut tx = self.writer().await?;
        self.saved(&mut tx, None).await?.ok_or(Error::Busy)?;
        let node = self.lesson.node as i64;
        let existing: Option<i64> = query_scalar(
            "SELECT id FROM memories WHERE scope=3 AND kind='player' AND node=? AND body=? ORDER BY id LIMIT 1",
        )
        .bind(node).bind(text).fetch_optional(&mut *tx).await.map_err(storage)?;
        if let Some(id) = existing {
            return Ok(id);
        }
        if crate::store::summary(&mut tx)
            .await
            .map_err(storage)?
            .revision
            != revision
        {
            return Err(Error::Busy);
        }
        let game = query_scalar("SELECT game_id FROM records WHERE id=?")
            .bind(self.lesson.record)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage)?;
        let id = crate::memories::insert(
            &mut tx,
            Note {
                scope: Scope::Teaching,
                source: Some(Source {
                    game,
                    record: self.lesson.record,
                    node,
                }),
                text: text.into(),
                origin: Origin::Player,
            },
        )
        .await
        .map_err(storage)?;
        query("INSERT INTO memory_search(rowid,body) SELECT id,body FROM memories WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        commit(tx, &CancellationToken::new()).await?;
        Ok(id)
    }

    pub fn position(&self) -> &PositionSnapshot {
        self.lesson.position()
    }

    pub fn hint(&self) -> LessonHint<'_> {
        let source = &self.lesson.source;
        let best = source.alternative.as_ref().unwrap_or(&source.played);
        let uci = &best.board.played.uci;
        match self.hints {
            0 => LessonHint::Hidden,
            1 => LessonHint::Origin(&uci[..2]),
            _ => LessonHint::Move(uci),
        }
    }

    async fn check(&self, db: &mut Db) -> Result<(), Error> {
        self.lesson.check_current(db).await?;
        let active: bool = query_scalar(
            "SELECT EXISTS(SELECT 1 FROM lesson_waits l
             JOIN dialogue_sessions s ON s.id=l.branch AND s.head=l.turn
             JOIN dialogue_turns t ON t.id=l.turn
             JOIN workspace w ON w.record_id=t.record_id AND w.black=t.black
                AND w.source_node IS t.source_node AND w.review_node IS t.review_node
             WHERE l.id=? AND l.branch=? AND l.checkpoint=? AND l.hints=? AND l.closed=0)",
        )
        .bind(self.id)
        .bind(self.branch)
        .bind(self.lesson.checkpoint)
        .bind(self.hints)
        .fetch_one(db)
        .await
        .map_err(storage)?;
        active.then_some(()).ok_or(Error::Busy)
    }

    async fn writer(&self) -> Result<Transaction<'static, Sqlite>, Error> {
        let mut tx = self
            .lesson
            .library
            .0
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(storage)?;
        self.check(&mut tx).await?;
        Ok(tx)
    }

    pub async fn reveal(&mut self) -> Result<LessonHint<'_>, Error> {
        let mut tx = self.writer().await?;
        let next = query_scalar(
            "UPDATE lesson_waits SET hints=hints+1 WHERE id=? AND hints<2 AND request IS NULL RETURNING hints")
            .bind(self.id).fetch_optional(&mut *tx).await.map_err(storage)?.ok_or(Error::Busy)?;
        commit(tx, &CancellationToken::new()).await?;
        self.hints = next;
        Ok(self.hint())
    }

    pub async fn exit(&self) -> Result<(), Error> {
        let mut tx = self.writer().await?;
        query("UPDATE lesson_waits SET closed=1 WHERE id=?")
            .bind(self.id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        commit(tx, &CancellationToken::new()).await
    }

    /// Replay from immutable evidence, including when no engine is installed.
    pub async fn feedback(&self) -> Result<Option<LessonFeedback<'_>>, Error> {
        let mut tx = self.lesson.library.0.begin().await.map_err(storage)?;
        self.check(&mut tx).await?;
        self.saved(&mut tx, None).await
    }

    async fn saved(
        &self,
        db: &mut Db,
        expected: Option<(i64, &str)>,
    ) -> Result<Option<LessonFeedback<'_>>, Error> {
        let row: Option<(i64,String,Option<i64>,Option<i64>)> = query_as(
            "SELECT request,uci,constrained_run,resulting_run FROM lesson_waits WHERE id=? AND request IS NOT NULL")
            .bind(self.id).fetch_optional(&mut *db).await.map_err(storage)?;
        let Some((request, uci, forced, child)) = row else {
            return Ok(None);
        };
        if expected.is_some_and(|key| key != (request, uci.as_str())) {
            return Err(Error::Busy);
        }
        let source = &self.lesson.source;
        let root = source.review.root.id;
        let replay = replay_runs(db, [Some(root), forced, child]).await?;
        let attempt = analysis::explain_replay(
            self.lesson.node,
            &self.lesson.line,
            source.review.budget(),
            &uci,
            replay,
        )
        .await?;
        let review = &attempt.review;
        if review.root.id != root
            || review.root.evidence != source.review.root.evidence
            || review.constrained.as_ref().map(|r| r.id) != forced
            || review.resulting.as_ref().map(|r| r.id) != child
        {
            return Err(Error::Storage);
        }
        Ok(Some(LessonFeedback { source, attempt }))
    }

    pub async fn submit(
        &self,
        request: i64,
        uci: &str,
        queue: &Queue,
        cancel: &CancellationToken,
    ) -> Result<LessonFeedback<'_>, Error> {
        if request <= 0 {
            return Err(Error::Candidates);
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let key = Some((request, uci));
        {
            let mut tx = self.lesson.library.0.begin().await.map_err(storage)?;
            self.check(&mut tx).await?;
            if let Some(saved) = self.saved(&mut tx, key).await? {
                return Ok(saved);
            }
        }
        let feedback = self.lesson.assess(queue, uci, cancel).await?;
        let mut tx = self.writer().await?;
        if let Some(saved) = self.saved(&mut tx, key).await? {
            return Ok(saved);
        }
        let review = &feedback.attempt.review;
        verify_profile(&mut tx, &feedback.source.review).await?;
        verify_profile(&mut tx, review).await?;
        query("UPDATE lesson_waits SET request=?,uci=?,constrained_run=?,resulting_run=?,submitted=unixepoch() WHERE id=?")
            .bind(request).bind(uci).bind(review.constrained.as_ref().map(|r|r.id))
            .bind(review.resulting.as_ref().map(|r|r.id)).bind(self.id)
            .execute(&mut *tx).await.map_err(storage)?;
        commit(tx, cancel).await?;
        Ok(feedback)
    }
}
