use adapters::Library;
use game_library::{Format, Import, LibraryStore};
use memory::{Change, MemoryStore, Note, Origin, Persona, Scope::*, Source, Tone};
use sqlx::{Connection, SqliteConnection, query, query_scalar};

const ROOT: Source = Source {
    game: 1,
    record: 1,
    node: 1,
};

fn pattern() -> Note {
    Note {
        scope: Profile,
        source: Some(ROOT),
        text: "Редко замечаю вилки".into(),
        origin: Origin::Pattern {
            sample: 10,
            counterexamples: 2,
            confidence_percent: 75,
        },
    }
}

fn summary(input: i64) -> Change {
    Change::Add(Note {
        scope: Dialogue,
        source: None,
        text: "Обсудить вилки".into(),
        origin: Origin::Summary(vec![input]),
    })
}

async fn setup(dir: &tempfile::TempDir) -> Library {
    let db = Library::open(dir.path()).await.unwrap();
    db.save(&Import::prepare(Format::Pgn, "fixture", "1.e4 *").unwrap())
        .await
        .unwrap();
    db
}

#[tokio::test]
async fn restart_forget_and_rebuild_from_backup() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup(&dir).await;
    let id = db.change(1, Change::Add(pattern())).await.unwrap().unwrap();
    let first = db.change(2, summary(id)).await.unwrap().unwrap();
    db.change(3, summary(first)).await.unwrap();
    let backup = db.backup().await.unwrap();
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let hits = db.recall(Profile, Some(ROOT), Some("ВИЛКИ")).await.unwrap();
    assert_eq!(hits.entries[0].note, pattern());
    assert!(!hits.entries[0].stale);
    assert_eq!(db.change(3, Change::Forget(id)).await.unwrap(), None);
    assert_eq!(
        db.recall(Dialogue, None, Some("вилки"))
            .await
            .unwrap()
            .entries
            .len(),
        2
    );
    assert_eq!(
        db.change(hits.revision, Change::Forget(id)).await.unwrap(),
        Some(id)
    );
    for scope in [Profile, Dialogue] {
        assert!(
            db.recall(scope, None, None)
                .await
                .unwrap()
                .entries
                .is_empty()
        );
    }
    assert!(!db.restore(&backup, 4, 0).await.unwrap());
    assert!(db.restore(&backup, 5, 0).await.unwrap());
    let page = db.recall(Dialogue, None, Some("вилки")).await.unwrap();
    assert_eq!(page.entries[0].note.origin, Origin::Summary(vec![first]));
    db.change(page.revision, Change::Correct(id, "Исправлено".into()))
        .await
        .unwrap();
    assert!(
        db.recall(Dialogue, None, None)
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    assert!(
        db.recall(Profile, None, Some("вилки"))
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(
        db.recall(Profile, None, Some("исправлено"))
            .await
            .unwrap()
            .entries[0]
            .note
            .origin,
        Origin::Player
    );
}

#[tokio::test]
async fn stale_patterns_rank_last_and_forget_clears_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup(&dir).await;
    let mut conn = SqliteConnection::connect(dir.path().join("tempo.sqlite3").to_str().unwrap())
        .await
        .unwrap();
    db.change(
        1,
        Change::Add(Note {
            origin: Origin::Player,
            ..pattern()
        }),
    )
    .await
    .unwrap();
    let id = db.change(2, Change::Add(pattern())).await.unwrap().unwrap();
    db.change(3, summary(id)).await.unwrap();
    query("UPDATE memories SET reviewed=unixepoch('now','-91 days')")
        .execute(&mut conn)
        .await
        .unwrap();
    let page = db.recall(Profile, None, None).await.unwrap();
    assert_eq!(page.entries[0].note.origin, Origin::Player);
    assert!(page.entries[1].stale);
    db.change(page.revision, Change::Forget(id)).await.unwrap();
    let ids: Vec<i64> =
        query_scalar("SELECT rowid FROM memory_search WHERE memory_search MATCH 'вилки'")
            .fetch_all(&mut conn)
            .await
            .unwrap();
    assert_eq!(ids, vec![page.entries[0].id]);
}

#[tokio::test]
async fn invalid_input_rolls_back_and_phrase_is_data() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup(&dir).await;
    let wrong = Source { game: 2, ..ROOT };
    assert!(db.recall(Profile, Some(wrong), None).await.is_err());
    for change in [
        summary(999),
        Change::Add(Note {
            source: Some(wrong),
            ..pattern()
        }),
        Change::Add(Note {
            text: "\0".into(),
            ..pattern()
        }),
        Change::Add(Note {
            origin: Origin::Pattern {
                sample: 1,
                counterexamples: 2,
                confidence_percent: 80,
            },
            ..pattern()
        }),
        Change::Forget(42),
    ] {
        assert!(db.change(1, change).await.is_err());
    }
    for (revision, scope) in [(1, Chess), (2, Teaching)] {
        let note = Note {
            scope,
            origin: Origin::Player,
            ..pattern()
        };
        assert!(
            db.change(revision, Change::Add(note))
                .await
                .unwrap()
                .is_some()
        );
        let hits = db.recall(scope, None, Some("вилки")).await.unwrap();
        assert_eq!(hits.entries.len(), 1);
        assert!(
            db.recall(scope, Some(Source { node: 2, ..ROOT }), Some("вилки"))
                .await
                .unwrap()
                .entries
                .is_empty()
        );
        assert!(
            db.recall(scope, None, Some("a\" OR вилки OR \"x"))
                .await
                .unwrap()
                .entries
                .is_empty()
        );
    }
}

#[tokio::test]
async fn style_guard_and_restored_tone_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup(&dir).await;
    let (page, initial) = db.inspect(Profile, None, 0).await.unwrap();
    assert_eq!(initial, Persona::default());
    for prompt in ["  ".to_owned(), "я".repeat(513), "\0".into()] {
        let invalid = Persona {
            tone: Tone::Friendly,
            prompt,
        };
        assert!(db.set_persona(page.revision, invalid).await.is_err());
    }
    let chosen = || Persona {
        tone: Tone::Adaptive,
        prompt: "Попроси сначала объяснить идею".into(),
    };
    assert!(db.set_persona(page.revision, chosen()).await.unwrap());
    assert!(!db.set_persona(page.revision, initial).await.unwrap());
    let name = db.backup().await.unwrap();
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let (page, current) = db.inspect(Profile, None, 0).await.unwrap();
    assert_eq!(current, chosen());
    assert!(
        db.set_persona(page.revision, Persona::default())
            .await
            .unwrap()
    );
    assert_eq!(
        db.inspect(Profile, None, 0).await.unwrap().1,
        Persona::default()
    );
    assert!(db.restore(&name, page.revision + 1, 0).await.unwrap());
    assert_eq!(db.inspect(Profile, None, 0).await.unwrap().1, chosen());
}

#[tokio::test]
async fn every_matching_note_is_reachable_in_bounded_pages() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup(&dir).await;
    for revision in 1..=51 {
        db.change(revision, Change::Add(pattern()))
            .await
            .unwrap()
            .unwrap();
    }
    let (first, _) = db.inspect(Profile, Some("вилки"), 0).await.unwrap();
    assert!(first.more);
    assert_eq!(first.entries.len(), 50);
    let (last, _) = db.inspect(Profile, Some("вилки"), 50).await.unwrap();
    assert!(!last.more);
    assert_eq!(last.entries.len(), 1);
    assert_eq!(last.entries[0].id, 1);
}
