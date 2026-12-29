/// Fixed output budget for every library read.
pub const PAGE_SIZE: usize = 25;
pub const MAX_COLLECTIONS: usize = 128;

#[derive(Debug)]
pub struct Collection(String);

impl Collection {
    pub fn new(name: &str) -> Option<Self> {
        let name = name.trim();
        (!name.is_empty() && name.chars().count() <= 64 && !name.contains(char::is_control))
            .then(|| Self(name.into()))
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum KindFilter {
    #[default]
    All,
    Games,
    Studies,
}

#[derive(Debug, Default)]
pub struct Search {
    player: String,
    kind: KindFilter,
    result: Option<String>,
    before: Option<i64>,
    pub collection: Option<Collection>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidSearch;

impl Search {
    pub fn new(
        player: &str,
        kind: KindFilter,
        result: Option<String>,
        before: Option<i64>,
    ) -> Result<Self, InvalidSearch> {
        if player.len() > 256
            || player.contains('\0')
            || before.is_some_and(|id| id <= 0)
            || result
                .as_deref()
                .is_some_and(|r| !matches!(r, "1-0" | "0-1" | "1/2-1/2" | "*"))
        {
            return Err(InvalidSearch);
        }
        Ok(Self {
            player: player
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase(),
            kind,
            result,
            before,
            collection: None,
        })
    }

    pub fn player(&self) -> &str {
        &self.player
    }
    pub fn kind(&self) -> Option<&'static str> {
        match self.kind {
            KindFilter::All => None,
            KindFilter::Games => Some("game"),
            KindFilter::Studies => Some("study"),
        }
    }
    pub fn result(&self) -> Option<&str> {
        self.result.as_deref()
    }
    pub fn before(&self) -> Option<i64> {
        self.before
    }
}

#[derive(Debug)]
pub struct Entry {
    pub collections: Vec<String>,
    pub id: i64,
    pub study: bool,
    pub white: String,
    pub black: String,
    pub date: String,
    pub result: String,
    pub ambiguous: bool,
}

#[derive(Debug)]
pub struct Page {
    pub collections: Vec<String>,
    pub entries: Vec<Entry>,
    pub next: Option<i64>,
}

pub trait LibraryReader {
    type Error;
    fn search(&self, query: &Search) -> impl Future<Output = Result<Page, Self::Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_unicode_and_rejects_unbounded_or_invalid_filters() {
        let query = Search::new("  ИВАН   Petrov ", KindFilter::Games, None, Some(4)).unwrap();
        assert_eq!(query.player(), "иван petrov");
        assert_eq!(query.kind(), Some("game"));
        for (player, result, cursor) in [
            ("x".repeat(257), None, None),
            ("a\0b".into(), None, None),
            ("".into(), Some("win".into()), None),
            ("".into(), None, Some(0)),
            ("".into(), None, Some(-1)),
        ] {
            assert!(Search::new(&player, KindFilter::All, result, cursor).is_err());
        }
    }
}
