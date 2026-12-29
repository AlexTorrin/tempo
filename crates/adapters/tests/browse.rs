use adapters::Library;
use game_library::{Format, Import, KindFilter, LibraryReader, LibraryStore, PAGE_SIZE, Search};
use sqlx::Connection;

async fn save(db: &Library, raw: &str) {
    db.save(&Import::prepare(Format::Pgn, "browse fixture", raw).unwrap())
        .await
        .unwrap();
}

fn query(player: &str, kind: KindFilter, result: Option<&str>, before: Option<i64>) -> Search {
    Search::new(player, kind, result.map(str::to_owned), before).unwrap()
}

#[tokio::test]
async fn search_is_literal_unicode_aware_deduplicated_and_read_only_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let raw = "[White \"Анна  А\"]\n[Black \"Bob_%\"]\n[Date \"2026.01.01\"]\n\n1.e4 {<script>hostile</script>} (1.d4) e5 1-0";
    save(&db, raw).await;
    save(&db, raw).await;
    save(&db, &raw.replace("hostile", "other annotation")).await;
    save(&db, "1.e5 *").await;
    db.save(&Import::prepare(Format::Fen, "study", "7k/8/8/8/8/8/8/7K b - - 0 42").unwrap())
        .await
        .unwrap();
    let revision = db.summary().await.unwrap().revision;
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let page = db
        .search(&query("  АННА   А ", KindFilter::Games, Some("1-0"), None))
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].white, "Анна  А");
    assert_eq!(page.entries[0].black, "Bob_%");
    assert_eq!(page.entries[0].date, "2026.01.01");
    assert!(!page.entries[0].ambiguous);
    assert_eq!(
        db.search(&query("_%", KindFilter::All, None, None))
            .await
            .unwrap()
            .entries
            .len(),
        1
    );
    for (player, result) in [("' OR 1=1 --", None), ("Анна", Some("0-1"))] {
        assert!(
            db.search(&query(player, KindFilter::All, result, None))
                .await
                .unwrap()
                .entries
                .is_empty()
        );
    }
    let studies = db
        .search(&query("", KindFilter::Studies, Some("*"), None))
        .await
        .unwrap();
    assert_eq!(studies.entries.len(), 1);
    assert!(studies.entries[0].study);
    assert!(studies.entries[0].white.is_empty());
    assert_eq!(db.summary().await.unwrap().revision, revision);
    // Both original annotation trees and raw bytes remain untouched by browsing.
    let mut connection = sqlx::SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap();
    let stored: Vec<u8> = sqlx::query_scalar("SELECT raw FROM imports ORDER BY id LIMIT 1")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert_eq!(stored, raw.as_bytes());
    let branches: i64 = sqlx::query_scalar("SELECT count(*) FROM nodes WHERE branch=1")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert_eq!(branches, 2);
}

#[tokio::test]
async fn pages_have_stable_ids_and_append_does_not_shift_the_next_page() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    for index in 0..(PAGE_SIZE + 2) {
        save(&db, &format!("[White \"Player {index}\"]\n\n1.e4 *")).await;
    }
    let first = db.search(&Search::default()).await.unwrap();
    assert_eq!(first.entries.len(), PAGE_SIZE);
    assert!(first.entries[0].id > first.entries[1].id);
    save(&db, "[White \"New\"]\n\n1.d4 *").await;
    let next = db
        .search(&query("", KindFilter::All, None, first.next))
        .await
        .unwrap();
    assert_eq!(next.entries.len(), 2);
    assert_eq!(next.next, None);
    assert!(
        next.entries
            .iter()
            .all(|entry| entry.id < first.next.unwrap())
    );
    assert_eq!(
        db.search(&Search::default()).await.unwrap().entries[0].white,
        "New"
    );
    db.close().await;
}

#[tokio::test]
async fn ambiguous_rows_are_separate_and_display_is_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    save(&db, "1.e4 {one} *").await;
    save(&db, "1.e4 {two} *").await;
    let rows = db.search(&Search::default()).await.unwrap().entries;
    assert_eq!(rows.len(), 2);
    assert!(rows[0].ambiguous);
    assert!(!rows[1].ambiguous);
    save(&db, &format!("[White \"{}\"]\n\n1.d4 *", "Я".repeat(300))).await;
    let rows = db.search(&Search::default()).await.unwrap().entries;
    assert_eq!(rows[0].white, format!("{}…", "Я".repeat(256)));
}

#[tokio::test]
async fn database_schema_failure_is_not_an_empty_success() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    // A real database failure, not production fixture data.
    let mut connection = sqlx::SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap();
    sqlx::query("DROP TABLE games")
        .execute(&mut connection)
        .await
        .unwrap();
    assert!(db.search(&Search::default()).await.is_err());
}

#[tokio::test]
async fn collections_are_revision_checked_literal_and_durable() {
    use game_library::Collection;
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    save(&db, "e4 *\n\nd4 *").await;
    for name in [" ", "x\0y", &"x".repeat(65)] {
        assert!(Collection::new(name).is_none());
    }
    let name = Collection::new("  Учёба_%  ").unwrap();
    assert!(db.collect(1, 1, &name, true).await.unwrap());
    assert!(!db.collect(1, 2, &name, true).await.unwrap());
    assert!(!db.collect(2, 1, &name, true).await.unwrap());
    assert!(!db.collect(2, 999, &name, true).await.unwrap());
    assert!(
        db.collect(2, 1, &Collection::new("Other").unwrap(), true)
            .await
            .unwrap()
    );
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let mut query = Search::default();
    query.collection = Collection::new("Учёба_%");
    let (summary, page) = db.browse(&query).await.unwrap();
    assert_eq!(summary.revision, 3);
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].collections, ["Other", "Учёба_%"]);
    assert!(db.collect(3, 1, &name, false).await.unwrap());
    let (summary, page) = db.browse(&query).await.unwrap();
    assert_eq!(summary.games, 2);
    assert!(page.entries.is_empty());
    assert_eq!(page.collections, ["Other"]);
}
