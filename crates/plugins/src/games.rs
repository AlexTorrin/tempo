use super::{Call, CancellationToken, Error, Node, NonZeroU64, Registry, Snapshot, Tool, parse};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    filter: Filter,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum Filter {
    LastRapidLoss,
}

#[derive(Debug, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Loss {
    pub account_id: i64,
    pub is_white: bool,
    pub started_utc: i64,
    pub game_id: i64,
    pub record_id: i64,
    pub root_id: i64,
    pub library_revision: i64,
}

/// Keep this handle in the host. Only its summary is visible to the model.
#[derive(Debug)]
pub struct Selection {
    session: NonZeroU64,
    loss: Loss,
}

impl Selection {
    pub fn summary(&self) -> &Loss {
        &self.loss
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Open {
    pub game_id: i64,
    pub record_id: i64,
    pub source_node_id: i64,
    pub revision: i64,
}

pub trait GameTools {
    fn last_loss(
        &self,
        account: Option<i64>,
    ) -> impl Future<Output = Result<Option<Loss>, Error>> + Send;

    /// Check cancellation and deadline until commit; always drain a started commit.
    fn open_source(
        &self,
        loss: &Loss,
        target: &Open,
        deadline: Instant,
        stop: &CancellationToken,
    ) -> impl Future<Output = Result<Snapshot, Error>> + Send;
}

impl Registry {
    /// Only the trusted host supplies the user's account choice.
    pub async fn search(
        &self,
        call: Call<'_>,
        account: Option<i64>,
        games: &impl GameTools,
        stop: &CancellationToken,
    ) -> Result<Option<Selection>, Error> {
        let timeout = self.authorize(&call, Tool::GamesSearch)?;
        let Search {
            filter: Filter::LastRapidLoss,
        } = parse(call.arguments)?;
        let result = tokio::select! {
            biased;
            _ = stop.cancelled() => return Err(Error::Cancelled),
            _ = tokio::time::sleep(timeout) => return Err(Error::Timeout),
            result = games.last_loss(account) => result?,
        };
        let Some(loss) = result else { return Ok(None) };
        if account.is_some_and(|id| id != loss.account_id)
            || [
                loss.account_id,
                loss.started_utc,
                loss.game_id,
                loss.record_id,
                loss.root_id,
                loss.library_revision,
            ]
            .iter()
            .any(|&v| v <= 0)
        {
            return Err(Error::InvalidResponse);
        }
        Ok(Some(Selection {
            session: self.session,
            loss,
        }))
    }

    pub async fn open(
        &self,
        call: Call<'_>,
        revision: i64,
        selection: &Selection,
        games: &impl GameTools,
        stop: &CancellationToken,
    ) -> Result<Snapshot, Error> {
        let timeout = self.authorize(&call, Tool::BoardOpen)?;
        let target: Open = parse(call.arguments)?;
        let loss = selection.summary();
        if self.session != selection.session
            || target.game_id != loss.game_id
            || target.record_id != loss.record_id
        {
            return Err(Error::Denied);
        }
        if target.source_node_id <= 0 || target.revision < 0 {
            return Err(Error::InvalidArguments);
        }
        if target.revision != revision {
            return Err(Error::Stale);
        }
        let next = revision.checked_add(1).ok_or(Error::InvalidArguments)?;
        let snapshot = games
            .open_source(loss, &target, Instant::now() + timeout, stop)
            .await?
            .validate(next)?;
        if snapshot.game_id != target.game_id
            || snapshot.record_id != target.record_id
            || snapshot.node != Node::Source(target.source_node_id)
        {
            return Err(Error::InvalidResponse);
        }
        Ok(snapshot)
    }
}
