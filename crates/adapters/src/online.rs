use crate::{Library, store};
use game_library::{OnlineGame, OnlineStore, Perspective};
use sqlx::{Error, SqliteConnection as Db, query, query_as, query_scalar};

impl OnlineStore for Library {
    type Error = Error;

    async fn save_online(&self, game: &OnlineGame<'_>) -> Result<Option<i64>, Error> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        let Some(id) = resolve(&mut tx, game).await? else {
            tx.rollback().await?;
            return Ok(None);
        };
        save_source(&mut tx, game, id).await?;
        let platform = game.platform().name();
        let owner = game.perspective();
        query(
            "INSERT INTO accounts(platform,username) VALUES(?,?)
               ON CONFLICT(platform,username) DO NOTHING",
        )
        .bind(platform)
        .bind(&owner.username)
        .execute(&mut *tx)
        .await?;
        query(
            "INSERT INTO account_games(platform,account_id,game_id,is_white)
               SELECT platform,id,?,? FROM accounts WHERE platform=? AND username=?
               ON CONFLICT(account_id,game_id) DO NOTHING",
        )
        .bind(id)
        .bind(owner.is_white)
        .bind(platform)
        .bind(&owner.username)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(id))
    }

    async fn perspectives(&self, game: i64) -> Result<Vec<Perspective>, Error> {
        let players: Vec<(String, bool)> = query_as(
            "SELECT a.username,p.is_white FROM account_games p JOIN accounts a ON a.id=p.account_id
             WHERE p.game_id=? ORDER BY p.is_white DESC",
        )
        .bind(game)
        .fetch_all(&self.0)
        .await?;
        Ok(players
            .into_iter()
            .map(|(username, is_white)| Perspective { username, is_white })
            .collect())
    }
}

async fn resolve(db: &mut Db, game: &OnlineGame<'_>) -> Result<Option<i64>, Error> {
    let key = game.identity();
    let existing: Option<(i64, bool)> = query_as(
        "SELECT g.id, (white=? AND black=? AND played_on=? AND root_fen=? AND moves=? AND result=?)
         FROM online_games o JOIN games g ON g.id=o.game_id WHERE platform=? AND external_id=?",
    )
    .bind(&key.white)
    .bind(&key.black)
    .bind(&key.date)
    .bind(&key.root)
    .bind(&key.moves)
    .bind(&key.result)
    .bind(game.platform().name())
    .bind(game.external())
    .fetch_optional(&mut *db)
    .await?;
    if let Some((id, matches)) = existing {
        return Ok(matches.then_some(id));
    }
    let id = store::insert_game(db, key, None).await?;
    query("INSERT INTO online_games(platform,external_id,game_id) VALUES(?,?,?)")
        .bind(game.platform().name())
        .bind(game.external())
        .bind(id)
        .execute(db)
        .await?;
    Ok(Some(id))
}

async fn save_source(db: &mut Db, game: &OnlineGame<'_>, id: i64) -> Result<(), Error> {
    let record = game.record();
    let digest = store::digest(record.raw);
    let exists: bool = query_scalar(
        "SELECT EXISTS(SELECT 1 FROM records r JOIN imports i ON i.id=r.import_id
         WHERE r.game_id=? AND i.digest=? AND i.raw=?)",
    )
    .bind(id)
    .bind(&digest)
    .bind(record.raw.as_bytes())
    .fetch_one(&mut *db)
    .await?;
    if !exists {
        let label = format!("{}:{}", game.platform().name(), game.external());
        let import = query("INSERT INTO imports(format,label,digest,raw) VALUES('pgn',?,?,?)")
            .bind(label)
            .bind(digest)
            .bind(record.raw.as_bytes())
            .execute(&mut *db)
            .await?
            .last_insert_rowid();
        store::insert_record(db, import, 1, 0, record, Some(id)).await?;
    }
    Ok(())
}
