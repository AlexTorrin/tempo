use game_library::BoardView;

pub const MAX_TURNS: i64 = 256;

#[derive(Debug)]
pub struct Exchange {
    pub player: String,
    pub coach: String,
}

impl Exchange {
    pub fn valid(&self) -> bool {
        super::valid_text(&self.player, 4096) && super::valid_text(&self.coach, 4096)
    }
}

#[derive(Debug)]
pub struct Turn {
    pub id: i64,
    pub exchange: Exchange,
    pub board_revision: i64,
    pub created_utc: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Branch {
    pub id: i64,
    pub revision: i64,
    pub parent: Option<i64>,
    pub fork_turn: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revisions {
    pub library: i64,
    pub board: i64,
}

pub struct Sessions {
    pub revisions: Revisions,
    /// Most recently saved or resumed first.
    pub branches: Vec<Branch>,
}

#[derive(Debug)]
pub struct Conversation {
    pub revisions: Revisions,
    pub branch: Branch,
    pub turns: Vec<Turn>,
    pub board: BoardView,
}

pub enum Action {
    Start(Exchange),
    Append {
        branch: i64,
        exchange: Exchange,
    },
    /// Include the selected turn and restore its board.
    Fork {
        branch: i64,
        turn: i64,
    },
    Resume(i64),
}

pub trait SessionStore {
    type Error;
    fn sessions(&self) -> impl Future<Output = Result<Sessions, Self::Error>> + Send;
    /// None means a revision conflict. Refresh sessions before retrying.
    fn dialogue(
        &self,
        expected: Revisions,
        action: Action,
    ) -> impl Future<Output = Result<Option<Conversation>, Self::Error>> + Send;
}
