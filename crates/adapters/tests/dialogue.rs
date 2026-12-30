use adapters::Library;
use game_library::{
    BoardAction as A, BoardNotice as N, BoardView, Format, Import, LibraryStore, NodeRef,
    WorkspaceStore,
};
use memory::dialogue::{Action, Exchange, MAX_TURNS, Revisions, SessionStore};
use sqlx::{Connection, SqliteConnection, query_scalar};

fn exchange(player: &str, coach: &str) -> Exchange {
    Exchange {
        player: player.into(),
        coach: coach.into(),
    }
}

async fn setup(dir: &tempfile::TempDir) -> (Library, i64) {
    let db = Library::open(dir.path()).await.unwrap();
    let game = db
        .save(&Import::prepare(Format::Pgn, "dialogue fixture", "1.e4 (1.d4) e5 *").unwrap())
        .await
        .unwrap()[0]
        .game_id
        .unwrap();
    (db, game)
}

async fn change(db: &Library, revision: i64, action: A) -> BoardView {
    let reply = db.workspace(Some((revision, action))).await.unwrap();
    assert_eq!(reply.notice, N::Ready);
    reply.view.unwrap()
}

async fn inspect(dir: &tempfile::TempDir) -> SqliteConnection {
    SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn branches_resume_exact_board_and_orientation_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (db, game) = setup(&dir).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let e4 = change(&db, root.revision, A::Play("e2e4".into())).await;
    let turned = change(&db, e4.revision, A::Flip).await;
    assert!(turned.black);
    let sessions = db.sessions().await.unwrap();
    assert_eq!(
        sessions.revisions,
        Revisions {
            library: 1,
            board: turned.revision
        }
    );
    assert!(sessions.branches.is_empty());
    let first = db
        .dialogue(
            sessions.revisions,
            Action::Start(exchange("Почему центр?", "Смотри на пешки.")),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.branch.id, 1);
    assert_eq!(first.branch.revision, 1);
    assert_eq!(first.branch.parent, None);
    assert_eq!(first.branch.fork_turn, None);
    assert_eq!(
        first.revisions,
        Revisions {
            library: 2,
            board: turned.revision
        }
    );
    assert_eq!(first.board.node, e4.node);
    assert_eq!(first.board.position.fen, e4.position.fen);
    assert!(first.board.black);
    assert_eq!(first.turns.len(), 1);
    assert_eq!(first.turns[0].exchange.player, "Почему центр?");
    assert_eq!(first.turns[0].exchange.coach, "Смотри на пешки.");
    assert_eq!(first.turns[0].board_revision, turned.revision);
    assert!(first.turns[0].created_utc > 0);
    let turn = first.turns[0].id;

    let trial = change(&db, first.revisions.board, A::Play("c7c5".into())).await;
    assert!(matches!(trial.node, NodeRef::Hypothesis(_)));
    assert!(trial.black);
    let second = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Append {
                branch: first.branch.id,
                exchange: exchange("Почему c5?", "Конь возьмёт."),
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second.branch.revision, 2);
    assert_eq!(second.turns.len(), 2);
    assert_eq!(second.board.node, trial.node);
    assert_eq!(second.board.position.fen, trial.position.fen);
    assert_eq!(second.turns[1].board_revision, trial.revision);

    let e5 = change(&db, second.revisions.board, A::Back).await;
    let e5 = change(&db, e5.revision, A::Play("e7e5".into())).await;
    assert!(matches!(e5.node, NodeRef::Source(_)));
    assert_ne!(e5.node, trial.node);
    let before_fork = db.sessions().await.unwrap();
    assert_eq!(before_fork.branches.len(), 1);
    assert_eq!(before_fork.branches[0].id, first.branch.id);
    assert_eq!(before_fork.branches[0].revision, 2);
    let forked = db
        .dialogue(
            before_fork.revisions,
            Action::Fork {
                branch: first.branch.id,
                turn,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(forked.branch.id, 2);
    assert_eq!(forked.branch.parent, Some(first.branch.id));
    assert_eq!(forked.branch.fork_turn, Some(turn));
    assert_eq!(forked.branch.revision, 1);
    assert_eq!(forked.turns.len(), 1);
    assert_eq!(forked.turns[0].id, turn);
    assert_eq!(forked.board.node, e4.node);
    assert_eq!(forked.board.position.fen, e4.position.fen);
    assert!(forked.board.black);
    assert_eq!(forked.revisions.board, e5.revision + 1);
    let workspace = db.workspace(None).await.unwrap();
    assert_eq!(workspace.revision, forked.revisions.board);
    assert_eq!(workspace.view.unwrap().node, e4.node);

    let order = db.sessions().await.unwrap();
    assert_eq!(
        order.branches.iter().map(|b| b.id).collect::<Vec<_>>(),
        [2, 1]
    );
    let resumed = db
        .dialogue(order.revisions, Action::Resume(first.branch.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.branch.id, 1);
    assert_eq!(resumed.branch.revision, 2);
    assert_eq!(
        resumed.turns.iter().map(|t| t.id).collect::<Vec<_>>(),
        second.turns.iter().map(|t| t.id).collect::<Vec<_>>()
    );
    assert_eq!(resumed.board.node, trial.node);
    assert_eq!(resumed.board.position.fen, trial.position.fen);
    assert!(resumed.board.black);
    assert_eq!(resumed.revisions.board, forked.revisions.board + 1);
    let workspace = db.workspace(None).await.unwrap();
    assert_eq!(workspace.revision, resumed.revisions.board);
    assert!(workspace.view.unwrap().black);
    let order = db.sessions().await.unwrap();
    assert_eq!(
        order.branches.iter().map(|b| b.id).collect::<Vec<_>>(),
        [1, 2]
    );

    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let reopened = db.sessions().await.unwrap();
    assert_eq!(reopened.revisions, resumed.revisions);
    assert_eq!(reopened.branches.len(), 2);
    let root_again = change(&db, reopened.revisions.board, A::First).await;
    assert!(matches!(root_again.node, NodeRef::Source(_)));
    let order = db.sessions().await.unwrap();
    let restored = db
        .dialogue(order.revisions, Action::Resume(first.branch.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(restored.board.node, trial.node);
    assert_eq!(restored.board.position.fen, trial.position.fen);
    assert!(restored.board.black);
    assert_eq!(restored.turns.len(), 2);
}

#[tokio::test]
async fn branches_stay_isolated_and_reject_foreign_or_invalid_writes() {
    let dir = tempfile::tempdir().unwrap();
    let (db, game) = setup(&dir).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let e4 = change(&db, root.revision, A::Play("e2e4".into())).await;
    let turned = change(&db, e4.revision, A::Flip).await;
    let first = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Start(exchange("Раз", "Ответ")),
        )
        .await
        .unwrap()
        .unwrap();
    let time = first.turns[0].id;
    let trial = change(&db, turned.revision, A::Play("c7c5".into())).await;
    let a = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Append {
                branch: first.branch.id,
                exchange: exchange("Два", "Ответ"),
            },
        )
        .await
        .unwrap()
        .unwrap();
    let a_time = a.turns[1].id;
    let b = db
        .dialogue(
            a.revisions,
            Action::Fork {
                branch: a.branch.id,
                turn: time,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b.board.node, e4.node);
    let b_grown = db
        .dialogue(
            b.revisions,
            Action::Append {
                branch: b.branch.id,
                exchange: exchange("Ветка", "Ответ"),
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b_grown.turns.len(), 2);
    assert_eq!(b_grown.turns[0].id, time);
    assert_ne!(b_grown.turns[1].id, a_time);
    assert_eq!(b_grown.board.node, e4.node);

    let current = db.sessions().await.unwrap();
    assert_eq!(current.branches.len(), 2);
    assert_eq!(
        current
            .branches
            .iter()
            .map(|b| b.revision)
            .collect::<Vec<_>>(),
        [2, 2]
    );
    let before = db.workspace(None).await.unwrap();
    for action in [
        Action::Fork {
            branch: b.branch.id,
            turn: a_time,
        },
        Action::Append {
            branch: 999,
            exchange: exchange("Нет", "Ветки"),
        },
        Action::Resume(999),
        Action::Append {
            branch: b.branch.id,
            exchange: exchange("   ", "Ответ"),
        },
        Action::Append {
            branch: b.branch.id,
            exchange: exchange("ок\0", "Ответ"),
        },
        Action::Append {
            branch: b.branch.id,
            exchange: exchange(&"д".repeat(2049), "Ответ"),
        },
    ] {
        assert!(db.dialogue(current.revisions, action).await.is_err());
        let after = db.workspace(None).await.unwrap();
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.view.unwrap().node, e4.node);
        let sessions = db.sessions().await.unwrap();
        assert_eq!(sessions.revisions, current.revisions);
        assert_eq!(sessions.branches, current.branches);
    }

    let a_resumed = db
        .dialogue(current.revisions, Action::Resume(a.branch.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(a_resumed.turns.len(), 2);
    assert_eq!(a_resumed.turns[1].id, a_time);
    assert_eq!(a_resumed.board.node, trial.node);
    let b_resumed = db
        .dialogue(a_resumed.revisions, Action::Resume(b.branch.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b_resumed.turns[1].id, b_grown.turns[1].id);
    assert_eq!(b_resumed.board.node, e4.node);
}

#[tokio::test]
async fn stale_revisions_and_corrupt_checkpoints_roll_back_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let (db, game) = setup(&dir).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let e4 = change(&db, root.revision, A::Play("e2e4".into())).await;
    let first = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Start(exchange("Старт", "Ответ")),
        )
        .await
        .unwrap()
        .unwrap();
    let stale = db.sessions().await.unwrap();
    let flipped = change(&db, e4.revision, A::Flip).await;
    assert!(
        db.dialogue(stale.revisions, Action::Start(exchange("Старое", "Ответ")))
            .await
            .unwrap()
            .is_none()
    );
    let after_stale_board = db.sessions().await.unwrap();
    assert_eq!(after_stale_board.revisions.board, flipped.revision);
    assert_eq!(after_stale_board.revisions.library, stale.revisions.library);
    assert_eq!(after_stale_board.branches.len(), 1);
    let second = db
        .dialogue(
            after_stale_board.revisions,
            Action::Start(exchange("Новое", "Ответ")),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second.branch.id, 2);
    assert!(
        db.dialogue(stale.revisions, Action::Start(exchange("Ещё", "Ответ")))
            .await
            .unwrap()
            .is_none()
    );
    let live = db.sessions().await.unwrap();
    assert_eq!(live.branches.len(), 2);
    assert_eq!(live.revisions.library, second.revisions.library);

    let turn = first.turns[0].id;
    sqlx::query("UPDATE dialogue_turns SET fen='8/8/8/8/8/8/8/8 w - - 0 1' WHERE id=?")
        .bind(turn)
        .execute(&mut inspect(&dir).await)
        .await
        .unwrap();
    let before_touched: i64 = query_scalar("SELECT touched FROM dialogue_sessions WHERE id=?")
        .bind(first.branch.id)
        .fetch_one(&mut inspect(&dir).await)
        .await
        .unwrap();
    let workspace = db.workspace(None).await.unwrap();
    let workspace_node = workspace.view.as_ref().unwrap().node;
    for action in [
        Action::Resume(first.branch.id),
        Action::Fork {
            branch: first.branch.id,
            turn,
        },
    ] {
        assert!(db.dialogue(live.revisions, action).await.is_err());
        let after = db.sessions().await.unwrap();
        assert_eq!(after.revisions, live.revisions);
        assert_eq!(after.branches, live.branches);
        assert_eq!(
            query_scalar::<_, i64>("SELECT touched FROM dialogue_sessions WHERE id=?")
                .bind(first.branch.id)
                .fetch_one(&mut inspect(&dir).await)
                .await
                .unwrap(),
            before_touched
        );
        let board = db.workspace(None).await.unwrap();
        assert_eq!(board.revision, workspace.revision);
        assert_eq!(board.view.unwrap().node, workspace_node);
    }
}

#[tokio::test]
async fn dialogue_limit_starts_a_fresh_branch() {
    let dir = tempfile::tempdir().unwrap();
    let (db, game) = setup(&dir).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let mut convo = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Start(exchange("1", "a")),
        )
        .await
        .unwrap()
        .unwrap();
    for n in 2..=MAX_TURNS {
        convo = db
            .dialogue(
                convo.revisions,
                Action::Append {
                    branch: convo.branch.id,
                    exchange: exchange(&n.to_string(), "a"),
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(convo.branch.revision, n);
    }
    assert_eq!(convo.turns.len(), MAX_TURNS as usize);
    let before = db.sessions().await.unwrap();
    assert!(
        db.dialogue(
            convo.revisions,
            Action::Append {
                branch: convo.branch.id,
                exchange: exchange("overflow", "a"),
            },
        )
        .await
        .is_err()
    );
    assert_eq!(db.sessions().await.unwrap().revisions, before.revisions);
    let fresh = db
        .dialogue(convo.revisions, Action::Start(exchange("новая", "ветка")))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.branch.revision, 1);
    assert_ne!(fresh.branch.id, convo.branch.id);
    assert_eq!(fresh.turns.len(), 1);
    assert_eq!(fresh.board.node, root.node);
}

#[tokio::test]
async fn backup_restore_preserves_branches_and_messages() {
    let dir = tempfile::tempdir().unwrap();
    let (db, game) = setup(&dir).await;
    let root = change(&db, 0, A::Open { game, record: None }).await;
    let e4 = change(&db, root.revision, A::Play("e2e4".into())).await;
    let trial = change(&db, e4.revision, A::Play("c7c5".into())).await;
    let first = db
        .dialogue(
            db.sessions().await.unwrap().revisions,
            Action::Start(exchange("Первый", "Ответ")),
        )
        .await
        .unwrap()
        .unwrap();
    let second = db
        .dialogue(
            first.revisions,
            Action::Append {
                branch: first.branch.id,
                exchange: exchange("Второй", "Ответ"),
            },
        )
        .await
        .unwrap()
        .unwrap();
    let forked = db
        .dialogue(
            second.revisions,
            Action::Fork {
                branch: first.branch.id,
                turn: first.turns[0].id,
            },
        )
        .await
        .unwrap()
        .unwrap();
    let backup = db.backup().await.unwrap();
    let before = db.sessions().await.unwrap();
    let live = db
        .dialogue(
            forked.revisions,
            Action::Start(exchange("Временный", "Удалится")),
        )
        .await
        .unwrap()
        .unwrap();
    let flipped = change(&db, live.revisions.board, A::Flip).await;
    let changed = db.sessions().await.unwrap();
    assert_eq!(changed.branches.len(), 3);
    assert!(
        !db.restore(&backup, changed.revisions.library, 0)
            .await
            .unwrap()
    );
    assert!(
        db.restore(&backup, changed.revisions.library, flipped.revision)
            .await
            .unwrap()
    );
    let restored = db.sessions().await.unwrap();
    assert_eq!(restored.branches, before.branches);
    assert!(restored.revisions.library > changed.revisions.library);
    assert_eq!(restored.revisions.board, flipped.revision + 1);
    assert!(
        db.dialogue(restored.revisions, Action::Resume(live.branch.id))
            .await
            .is_err()
    );
    let after_failed = db.sessions().await.unwrap();
    assert_eq!(after_failed.revisions, restored.revisions);
    assert_eq!(after_failed.branches, before.branches);
    let resumed = db
        .dialogue(restored.revisions, Action::Resume(first.branch.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.branch.revision, 2);
    assert_eq!(resumed.turns.len(), second.turns.len());
    for (left, right) in resumed.turns.iter().zip(&second.turns) {
        assert_eq!(left.id, right.id);
        assert_eq!(left.exchange.player, right.exchange.player);
        assert_eq!(left.exchange.coach, right.exchange.coach);
        assert_eq!(left.board_revision, right.board_revision);
        assert_eq!(left.created_utc, right.created_utc);
    }
    assert_eq!(resumed.board.node, trial.node);
    assert_eq!(resumed.board.position.fen, trial.position.fen);
    assert!(!resumed.board.black);
    db.close().await;
    let reopened = Library::open(dir.path()).await.unwrap();
    let sessions = reopened.sessions().await.unwrap();
    assert_eq!(sessions.branches.len(), 2);
    assert_eq!(
        reopened.workspace(None).await.unwrap().revision,
        resumed.revisions.board
    );
}
