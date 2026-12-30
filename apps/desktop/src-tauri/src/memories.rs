use crate::board::{id, number};
use adapters::Library;
use game_library::NodeRef;
use memory::{Change, Entry, MemoryStore, Note, Origin, Page, Persona, Scope, Source, Tone};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

#[derive(Clone, Copy, Deserialize, Serialize, TS)]
pub enum MemoryScope {
    Chess,
    Profile,
    Teaching,
    Dialogue,
}

impl From<MemoryScope> for Scope {
    fn from(scope: MemoryScope) -> Self {
        match scope {
            MemoryScope::Chess => Self::Chess,
            MemoryScope::Profile => Self::Profile,
            MemoryScope::Teaching => Self::Teaching,
            MemoryScope::Dialogue => Self::Dialogue,
        }
    }
}

#[derive(Deserialize, Serialize, TS)]
pub enum Preset {
    Friendly,
    Strict,
    Socratic,
    Adaptive,
}

#[derive(Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Style {
    preset: Preset,
    prompt: String,
}

impl From<Persona> for Style {
    fn from(style: Persona) -> Self {
        Self {
            preset: match style.tone {
                Tone::Friendly => Preset::Friendly,
                Tone::Strict => Preset::Strict,
                Tone::Socratic => Preset::Socratic,
                Tone::Adaptive => Preset::Adaptive,
            },
            prompt: style.prompt,
        }
    }
}

impl From<Style> for Persona {
    fn from(style: Style) -> Self {
        Self {
            tone: match style.preset {
                Preset::Friendly => Tone::Friendly,
                Preset::Strict => Tone::Strict,
                Preset::Socratic => Tone::Socratic,
                Preset::Adaptive => Tone::Adaptive,
            },
            prompt: style.prompt,
        }
    }
}

#[derive(Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
pub struct MemorySource {
    game: String,
    record: String,
    node: String,
}

impl TryFrom<MemorySource> for Source {
    type Error = ();

    fn try_from(value: MemorySource) -> Result<Self, ()> {
        let Some(NodeRef::Source(node)) = NodeRef::parse(&value.node) else {
            return Err(());
        };
        Ok(Self {
            game: id(&value.game)?,
            record: id(&value.record)?,
            node,
        })
    }
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct MemoryInput {
    session: String,
    request: String,
    revision: String,
    scope: MemoryScope,
    phrase: Option<String>,
    offset: u32,
    action: MemoryAction,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub enum MemoryAction {
    Read,
    Add {
        text: String,
        source: Option<MemorySource>,
    },
    Correct {
        id: String,
        text: String,
    },
    Forget(String),
    Export(String),
    SetStyle(Style),
    Reset,
}

#[derive(Serialize, TS)]
pub enum Provenance {
    Player,
    Pattern {
        sample: u32,
        exceptions: u32,
        confidence: u8,
    },
    Summary(Vec<String>),
}

#[derive(Serialize, TS)]
pub struct MemoryRow {
    id: String,
    text: String,
    source: Option<MemorySource>,
    origin: Provenance,
    reviewed: String,
    stale: bool,
}

impl From<Entry> for MemoryRow {
    fn from(value: Entry) -> Self {
        let note = value.note;
        Self {
            id: value.id.to_string(),
            text: note.text,
            source: note.source.map(|s| MemorySource {
                game: s.game.to_string(),
                record: s.record.to_string(),
                node: NodeRef::Source(s.node).key(),
            }),
            origin: match note.origin {
                Origin::Player => Provenance::Player,
                Origin::Pattern {
                    sample,
                    counterexamples,
                    confidence_percent,
                } => Provenance::Pattern {
                    sample,
                    exceptions: counterexamples,
                    confidence: confidence_percent,
                },
                Origin::Summary(ids) => {
                    Provenance::Summary(ids.iter().map(i64::to_string).collect())
                }
            },
            reviewed: value.reviewed_utc.to_string(),
            stale: value.stale,
        }
    }
}

#[derive(Serialize, TS)]
pub struct MemoryReply {
    session: String,
    request: String,
    revision: String,
    conflict: bool,
    entries: Vec<MemoryRow>,
    more: bool,
    style: Style,
    exported: Option<String>,
}

fn visible(page: &Page, key: &str) -> Result<i64, ()> {
    let target = id(key)?;
    if !page.entries.iter().any(|entry| entry.id == target) {
        return Err(());
    }
    Ok(target)
}

async fn apply(db: &Library, page: &Page, scope: Scope, action: MemoryAction) -> Result<bool, ()> {
    let change = match action {
        MemoryAction::Add { text, source } => Change::Add(Note {
            scope,
            source: source.map(Source::try_from).transpose()?,
            text,
            origin: Origin::Player,
        }),
        MemoryAction::Correct { id, text } => Change::Correct(visible(page, &id)?, text),
        MemoryAction::Forget(key) => Change::Forget(visible(page, &key)?),
        MemoryAction::SetStyle(style) => {
            return db
                .set_persona(page.revision, style.into())
                .await
                .map_err(|_| ());
        }
        MemoryAction::Reset => {
            return db
                .set_persona(page.revision, Persona::default())
                .await
                .map_err(|_| ());
        }
        _ => return Err(()),
    };
    Ok(db
        .change(page.revision, change)
        .await
        .map_err(|_| ())?
        .is_some())
}

async fn export(directory: PathBuf, scope: MemoryScope, row: &MemoryRow) -> Result<String, ()> {
    let document = serde_json::json!({"version":1,"scope":scope,"entry":row});
    let body = serde_json::to_string_pretty(&document).map_err(|_| ())?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::library::write_export(&directory, &body, "json")
    })
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}

pub async fn handle(
    db: &Library,
    directory: PathBuf,
    input: MemoryInput,
) -> Result<MemoryReply, ()> {
    if !memory::valid_text(&input.session, 80) || !memory::valid_text(&input.request, 80) {
        return Err(());
    }
    let expected = number(&input.revision)?;
    let scope = input.scope.into();
    let read = || db.inspect(scope, input.phrase.as_deref(), input.offset);
    let (mut page, mut style) = read().await.map_err(|_| ())?;
    let mut conflict = false;
    let mut key = None;
    match input.action {
        MemoryAction::Read => (),
        _ if page.revision != expected => conflict = true,
        MemoryAction::Export(target) => {
            key = Some(visible(&page, &target)?.to_string());
        }
        action => {
            conflict = !apply(db, &page, scope, action).await?;
            (page, style) = read().await.map_err(|_| ())?;
        }
    }
    let entries: Vec<_> = page.entries.into_iter().map(MemoryRow::from).collect();
    let exported = if let Some(key) = key {
        let row = entries.iter().find(|row| row.id == key).ok_or(())?;
        Some(export(directory, input.scope, row).await?)
    } else {
        None
    };
    Ok(MemoryReply {
        session: input.session,
        request: input.request,
        revision: page.revision.to_string(),
        conflict,
        entries,
        more: page.more,
        style: style.into(),
        exported,
    })
}

#[cfg(test)]
mod tests;
