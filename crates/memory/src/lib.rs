//! Personal notes are descriptive. They cannot establish engine evidence.
pub mod dialogue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum Scope {
    Chess = 1,
    Profile,
    Teaching,
    Dialogue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub game: i64,
    pub record: i64,
    pub node: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Origin {
    Player,
    Pattern {
        sample: u32,
        counterexamples: u32,
        confidence_percent: u8,
    },
    Summary(Vec<i64>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Note {
    pub scope: Scope,
    pub source: Option<Source>,
    pub text: String,
    pub origin: Origin,
}

pub fn valid_text(text: &str, max_bytes: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_bytes && !text.contains('\0')
}

impl Note {
    pub fn valid(&self) -> bool {
        if !valid_text(&self.text, 4096) || (self.scope == Scope::Chess && self.source.is_none()) {
            return false;
        }
        match &self.origin {
            Origin::Player => true,
            Origin::Pattern {
                sample,
                counterexamples,
                confidence_percent,
            } => self.source.is_some() && sample > counterexamples && *confidence_percent <= 100,
            Origin::Summary(ids) => {
                self.scope == Scope::Dialogue
                    && (1..=32).contains(&ids.len())
                    && ids
                        .iter()
                        .enumerate()
                        .all(|(i, id)| *id > 0 && !ids[..i].contains(id))
            }
        }
    }
}

#[derive(Debug)]
pub struct Entry {
    pub id: i64,
    pub note: Note,
    pub reviewed_utc: i64,
    pub stale: bool,
}

pub struct Page {
    pub revision: i64,
    pub entries: Vec<Entry>,
    pub more: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    Friendly,
    Strict,
    #[default]
    Socratic,
    Adaptive,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Persona {
    pub tone: Tone,
    pub prompt: String,
}

impl Persona {
    pub fn valid(&self) -> bool {
        self.prompt.is_empty() || valid_text(&self.prompt, 1024)
    }
}

pub enum Change {
    Add(Note),
    /// A player correction supersedes the original inference.
    Correct(i64, String),
    Forget(i64),
}

pub trait MemoryStore {
    type Error;
    /// Settings reads notes and style at a single library revision.
    fn inspect(
        &self,
        scope: Scope,
        phrase: Option<&str>,
        offset: u32,
    ) -> impl Future<Output = Result<(Page, Persona), Self::Error>> + Send;
    fn set_persona(
        &self,
        revision: i64,
        persona: Persona,
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send;
    fn recall(
        &self,
        scope: Scope,
        source: Option<Source>,
        phrase: Option<&str>,
    ) -> impl Future<Output = Result<Page, Self::Error>> + Send;
    /// Returns the affected ID, or None on a library revision conflict.
    fn change(
        &self,
        revision: i64,
        change: Change,
    ) -> impl Future<Output = Result<Option<i64>, Self::Error>> + Send;
}
