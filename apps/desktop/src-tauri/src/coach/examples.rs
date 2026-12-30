use super::{CoachAction, CoachInput, CoachOutcome, Dialogue, Library, id, number};
use memory::{MemoryStore, Scope, dialogue::Revisions};

pub(super) async fn run(
    db: &Library,
    input: &CoachInput,
    dialogue: &mut Dialogue,
) -> Result<CoachOutcome, ()> {
    let expected = Revisions {
        board: number(&input.revision)?,
        library: number(&input.library)?,
    };
    match &input.action {
        CoachAction::Examples(phrase) => {
            let page = db
                .recall(
                    Scope::Teaching,
                    None,
                    (!phrase.is_empty()).then_some(phrase.as_str()),
                )
                .await
                .map_err(|_| ())?;
            if page.revision != expected.library {
                return Ok(CoachOutcome::Stale);
            }
            Ok(CoachOutcome::Examples(
                page.entries
                    .into_iter()
                    .filter(|e| e.note.source.is_some())
                    .map(Into::into)
                    .collect(),
            ))
        }
        CoachAction::Example(key) => match db.open_example(expected, id(key)?).await {
            Ok(true) => {
                dialogue.card = None;
                dialogue.wait = None;
                Ok(CoachOutcome::Restored)
            }
            Ok(false) => Ok(CoachOutcome::Stale),
            Err(_) => Ok(CoachOutcome::Failed),
        },
        _ => Err(()),
    }
}
