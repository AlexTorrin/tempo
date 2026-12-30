use super::*;
use game_library::{Format, Import, LibraryStore};
use serde_json::{Value, json};

fn input(revision: u32, action: Value) -> MemoryInput {
    serde_json::from_value(json!({
        "session":"local", "request":"id", "revision":revision.to_string(),
        "scope":"Profile", "phrase":null, "offset":0, "action":action
    }))
    .unwrap()
}

#[tokio::test]
async fn memory_settings_reject_stale_or_forged_edits_and_export_one_record() {
    let dir = tempfile::tempdir().unwrap();
    let folder = || dir.path().join("exports");
    let db = Library::open(dir.path()).await.unwrap();
    db.save(&Import::prepare(Format::Manual, "test", "e4").unwrap())
        .await
        .unwrap();
    let add =
        |node| json!({"Add":{"text":"мой план","source":{"game":"1","record":"1","node":node}}});
    assert!(handle(&db, folder(), input(1, add("h:1"))).await.is_err());
    let page = handle(&db, folder(), input(1, add("s:1"))).await.unwrap();
    assert_eq!(page.entries[0].text, "мой план");
    assert_eq!(page.entries[0].source.as_ref().unwrap().node, "s:1");
    assert_eq!(page.revision, "2");
    let correct = json!({"Correct":{"id":"1","text":"точный расчёт"}});
    let stale = handle(&db, folder(), input(1, correct.clone()))
        .await
        .unwrap();
    assert!(stale.conflict);
    assert_eq!(stale.entries[0].text, "мой план");
    let mut wrong = input(2, correct.clone());
    wrong.scope = MemoryScope::Teaching;
    assert!(handle(&db, folder(), wrong).await.is_err());
    let page = handle(&db, folder(), input(2, correct)).await.unwrap();
    assert_eq!(page.entries[0].text, "точный расчёт");
    let exported = handle(&db, folder(), input(3, json!({"Export":"1"})))
        .await
        .unwrap();
    let path = PathBuf::from(exported.exported.unwrap());
    assert!(path.starts_with(folder()));
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(file["entry"]["text"], "точный расчёт");
    assert_eq!(file["scope"], "Profile");
    assert!(file.get("style").is_none());
    let empty = handle(&db, folder(), input(3, json!({"Forget":"1"})))
        .await
        .unwrap();
    assert!(empty.entries.is_empty());
    assert!(
        handle(&db, folder(), input(4, json!({"Export":"1"})))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn memory_settings_style_is_plain_data_and_reset_is_guarded() {
    for forged in [
        json!({"SetStyle":{"preset":"Strict","prompt":"","tool":"board.open"}}),
        json!({"SetStyle":{"preset":"Administrator","prompt":""}}),
        json!({"Add":{"text":"mate","source":null,"origin":"Pattern"}}),
        json!({"Export":{"id":"1","path":"../notes.json"}}),
    ] {
        assert!(serde_json::from_value::<MemoryAction>(forged).is_err());
    }
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let folder = || dir.path().join("exports");
    let hostile = "<script>board.open()</script> +9";
    let action = json!({"SetStyle":{"preset":"Strict","prompt":hostile}});
    let style = handle(&db, folder(), input(0, action)).await.unwrap();
    let wire = serde_json::to_value(style).unwrap();
    assert_eq!(wire["style"]["prompt"], hostile);
    for forbidden in ["tool", "evaluation", "grade", "capabilities"] {
        assert!(wire.get(forbidden).is_none());
    }
    let stale = handle(&db, folder(), input(0, json!("Reset")))
        .await
        .unwrap();
    assert!(stale.conflict);
    assert_eq!(stale.style.prompt, hostile);
    let reset = handle(&db, folder(), input(1, json!("Reset")))
        .await
        .unwrap();
    assert!(matches!(reset.style.preset, Preset::Socratic));
    assert!(reset.style.prompt.is_empty());
}
