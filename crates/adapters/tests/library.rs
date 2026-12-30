use adapters::Library;
use game_library::{Decision, Format, Import, LibraryStore, Saved};
use sha2::{Digest, Sha256};
use sqlx::{Connection, SqliteConnection, query, query_scalar};
use tempfile::{TempDir, tempdir};

const FIRST: &str = "[White \"Анна  А\"]\n[Black \"Bob\"]\n[Date \"2026.01.01\"]\n[Round \"1\"]\n\n1.e4 {first} e5 1-0";
const OTHER: &str = "[White \" анна а \"]\n[Black \"BOB\"]\n[Date \"2026-01-01\"]\n[Round \"1\"]\n\n1.e4 {second} (1.d4 $5) e5 1-0";

async fn inspect(dir: &TempDir) -> SqliteConnection {
    SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("tempo.sqlite3")),
    )
    .await
    .unwrap()
}

async fn save(db: &Library, format: Format, raw: &str) -> Vec<Saved> {
    db.save(&Import::prepare(format, "local", raw).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn restart_preserves_identity_sources_annotations_and_order() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let first = save(&db, Format::Pgn, FIRST).await;
    assert_eq!(first[0].decision, Decision::Created);
    db.close().await;
    let db = Library::open(dir.path()).await.unwrap();
    let retry = save(&db, Format::Pgn, FIRST).await;
    assert_eq!(retry[0].import_id, first[0].import_id);
    assert_eq!(retry[0].decision, Decision::Duplicate);
    let second = save(&db, Format::Pgn, OTHER).await;
    assert_eq!(second[0].game_id, first[0].game_id);
    assert_eq!(second[0].decision, Decision::Duplicate);
    let mut conn = inspect(&dir).await;
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM games),(SELECT count(*) FROM imports),
         (SELECT count(*) FROM nodes),(SELECT count(*) FROM positions)",
    )
    .fetch_one(&mut conn)
    .await
    .unwrap();
    assert_eq!(counts, (1, 2, 7, 4));
    let comments: Vec<String> =
        query_scalar("SELECT comments FROM nodes WHERE san='e4' ORDER BY id")
            .fetch_all(&mut conn)
            .await
            .unwrap();
    assert_eq!(comments, ["[\"first\"]", "[\"second\"]"]);
    let branch:(String,String,Vec<u8>,i64) = sqlx::query_as(
        "SELECT n.san,n.uci,n.nags,p.ply FROM nodes n JOIN nodes p ON p.id=n.parent WHERE n.branch=1"
    ).fetch_one(&mut conn).await.unwrap();
    assert_eq!(branch, ("d4".into(), "d2d4".into(), vec![5], 0));
    assert!(
        query("UPDATE imports SET raw=x'00'")
            .execute(&mut conn)
            .await
            .is_err()
    );
    assert!(
        query("DELETE FROM imports")
            .execute(&mut conn)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn collision_requires_review_and_retry_is_stable() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let first = save(&db, Format::Pgn, FIRST).await;
    let conflict = OTHER.replace("Round \"1\"", "Round \"2\"");
    let second = save(&db, Format::Pgn, &conflict).await;
    assert_eq!(
        second[0].decision,
        Decision::Ambiguous {
            candidate: first[0].game_id.unwrap()
        }
    );
    assert_ne!(second[0].game_id, first[0].game_id);
    assert_eq!(save(&db, Format::Pgn, &conflict).await, second);
    save(&db, Format::Pgn, "e4 e5 *").await;
    assert!(matches!(
        save(&db, Format::Pgn, "1.e4 {note} e5 *").await[0].decision,
        Decision::Ambiguous { .. }
    ));
    for changed in [
        FIRST.replace("Bob", "Joe"),
        FIRST.replace("01.01", "01.02"),
        FIRST.replace("e5", "c5"),
        FIRST.replace("1-0", "0-1"),
    ] {
        assert_eq!(
            save(&db, Format::Pgn, &changed).await[0].decision,
            Decision::Created
        );
    }
}

#[tokio::test]
async fn invalid_neighbor_remains_a_diagnostic_with_exact_utf8_bytes() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let raw = "1.e4 {да} *\r\n\r\n1.e5 *\r\n\r\n1.d4 *";
    let saved = save(&db, Format::Pgn, raw).await;
    assert_eq!(saved.len(), 3);
    assert!(saved[0].game_id.is_some() && saved[2].game_id.is_some());
    assert_eq!(saved[1].game_id, None);
    assert!(matches!(
        saved[1].decision,
        Decision::Rejected { ply: 1, .. }
    ));
    let mut conn = inspect(&dir).await;
    let (bytes, hash, rejected, ply): (Vec<u8>, Vec<u8>, Vec<u8>, i64) = sqlx::query_as(
        "SELECT i.raw,i.digest,substr(i.raw,r.byte_start+1,r.byte_len),r.error_ply
         FROM imports i JOIN records r ON i.id=r.import_id WHERE r.ordinal=2",
    )
    .fetch_one(&mut conn)
    .await
    .unwrap();
    assert_eq!(bytes, raw.as_bytes());
    assert_eq!(hash, Sha256::digest(raw.as_bytes()).to_vec());
    assert_eq!(rejected, b"1.e5 *\r\n\r\n");
    assert_eq!(ply, 1);
}

#[tokio::test]
async fn fen_is_a_study_and_manual_moves_are_verified() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let fen = "7k/8/8/8/8/8/8/7K b - - 0 42";
    save(&db, Format::Fen, fen).await;
    assert_eq!(db.pending_quick().await.unwrap(), 0);
    save(&db, Format::Manual, "e4 e5 Nf3").await;
    assert!(matches!(
        save(&db, Format::Manual, "e4 e5 e5").await[0].decision,
        Decision::Rejected { ply: 3, .. }
    ));
    assert!(matches!(
        save(&db, Format::Fen, "invalid").await[0].decision,
        Decision::Rejected { ply: 0, .. }
    ));
    assert_eq!(db.pending_quick().await.unwrap(), 1);
    let mut conn = inspect(&dir).await;
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT kind,moves FROM games ORDER BY id")
        .fetch_all(&mut conn)
        .await
        .unwrap();
    assert_eq!(
        rows,
        vec![
            ("study".into(), "".into()),
            ("game".into(), "e2e4 e7e5 g1f3".into())
        ]
    );
}

#[tokio::test]
async fn write_failure_rolls_back_the_whole_batch_and_can_retry() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut conn = inspect(&dir).await;
    query(
        "CREATE TRIGGER fail BEFORE INSERT ON nodes WHEN NEW.san='d4'
           BEGIN SELECT RAISE(ABORT,'injected'); END",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    let batch = Import::prepare(Format::Pgn, "x", "e4 *\n\nd4 *").unwrap();
    assert!(db.save(&batch).await.is_err());
    let count:i64 = query_scalar("SELECT (SELECT count(*) FROM imports)+(SELECT count(*) FROM games)
        +(SELECT count(*) FROM positions)+(SELECT count(*) FROM nodes)+(SELECT count(*) FROM records)")
        .fetch_one(&mut conn).await.unwrap();
    assert_eq!(count, 0);
    query("DROP TRIGGER fail").execute(&mut conn).await.unwrap();
    assert_eq!(db.save(&batch).await.unwrap().len(), 2);
}

#[tokio::test]
async fn position_lookup_confirms_fen_even_when_key_matches() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let mut conn = inspect(&dir).await;
    let fen = "7k/8/8/8/8/8/8/7K b - - 0 42";
    query("INSERT INTO positions(lookup,fen) VALUES(?, 'different')")
        .bind(Sha256::digest(fen.as_bytes()).to_vec())
        .execute(&mut conn)
        .await
        .unwrap();
    save(&db, Format::Fen, fen).await;
    let stored: String =
        query_scalar("SELECT fen FROM nodes JOIN positions ON position_id=positions.id")
            .fetch_one(&mut conn)
            .await
            .unwrap();
    assert_eq!(stored, fen);
}

#[tokio::test]
async fn concurrent_retries_create_one_copy() {
    let dir = tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let other = Library::open(dir.path()).await.unwrap();
    let (left, right) = tokio::join!(
        save(&db, Format::Pgn, FIRST),
        save(&other, Format::Pgn, FIRST)
    );
    assert_eq!(left[0].import_id, right[0].import_id);
    assert_eq!(left[0].game_id, right[0].game_id);
    assert_ne!(left[0].decision, right[0].decision);
}
