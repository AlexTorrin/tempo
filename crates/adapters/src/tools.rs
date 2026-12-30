use crate::Library;
use game_library::{NodeRef, WorkspaceStore};
use plugins::{BoardReader, Error, Node, Snapshot};

impl BoardReader for Library {
    async fn snapshot(&self, revision: i64) -> Result<Snapshot, Error> {
        let state = self.workspace(None).await.map_err(|_| Error::Unavailable)?;
        if state.revision != revision {
            return Err(Error::Stale);
        }
        let view = state.view.ok_or(Error::NoBoard)?;
        let line = view.replay().ok_or(Error::InvalidResponse)?;
        Ok(Snapshot {
            revision: view.revision,
            game_id: view.game,
            record_id: view.record,
            node: match view.node {
                NodeRef::Source(id) => Node::Source(id),
                NodeRef::Hypothesis(id) => Node::Hypothesis(id),
            },
            fen: line.current().fen(),
        })
    }
}
