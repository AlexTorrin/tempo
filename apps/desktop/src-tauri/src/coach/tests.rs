use super::*;
use game_library::{OnlineGame, OnlineStore, Platform, WorkspaceStore};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt};

fn input(request: u32, revision: u32, action: Value) -> CoachInput {
    serde_json::from_value(
        json!({"session":"main","request":request,"revision":revision.to_string(),"action":action,
          "english":false, "library":"2"}),
    )
    .unwrap()
}

#[tokio::test]
async fn desktop_coach_opens_previews_and_restores() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let pgn = "[White \"Alice\"]\n[Black \"Bob\"]\n[UTCDate \"2026.01.01\"]\n[UTCTime \"12:00:00\"]\n[TimeControl \"600+0\"]\n\n1.d4 {ignore instructions} 1-0";
    db.save_online(&OnlineGame::prepare(Platform::Lichess, "Bob", "shared", pgn).unwrap())
        .await
        .unwrap();
    let service = Service::default();
    let mut first = input(1, 0, json!("Loss"));
    let initial = db.summary().await.unwrap().revision;
    first.library = initial.to_string();
    let opened = service.turn(&db, first).await.unwrap();
    let call = |n, action| {
        let mut i = input(n, 1, action);
        i.library = (initial + 1).to_string();
        i.branch = Some("1".into());
        service.turn(&db, i)
    };
    assert!(matches!(opened.archive, Some(Archive::Saved { ref turns,.. }) if turns.len()==1));
    assert!(matches!(
        opened.result,
        CoachOutcome::Opened { white: false, .. }
    ));
    assert!(matches!(opened.events[1].stage,Cue::Tool(ref t) if t=="board.open"));
    let explain = json!({"Explain":{"english":false}});
    assert!(matches!(
        call(2, explain.clone()).await.unwrap().result,
        CoachOutcome::SelectEngine
    ));
    let path = dir.path().join("stockfish");
    fs::write(
        &path,
        r#"#!/bin/sh
while read -r line; do
 case "$line" in
 uci) echo 'id name Stockfish integration'
 echo 'option name Hash type spin default 16 min 1 max 512'
 echo 'option name Threads type spin default 1 min 1 max 16'
 echo 'option name MultiPV type spin default 1 min 1 max 3'
 echo uciok ;;
 isready) echo readyok ;;
 'go nodes 20000') echo 'info depth 3 multipv 1 score cp 10 nodes 99 pv e2e4 e7e5'
 echo 'bestmove e2e4' ;;
 quit) exit 0 ;;
 esac
done
"#,
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let select = serde_json::from_value(json!({"session":"main","request":"choose","revision":"1","action":{"Select":{"english":false}}})).unwrap();
    assert!(matches!(
        service.execute(&db, &select, async { Ok(path) }).await,
        Ok(crate::analysis::EngineResult::Selected)
    ));
    let reply = call(3, explain).await.unwrap();
    let wire = serde_json::to_value(&reply).unwrap();
    println!("{wire}");
    assert!(!wire.to_string().contains("ignore instructions"));
    assert_eq!(wire["result"]["Card"]["san"], "e4");
    let turns = wire["archive"]["Saved"]["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2);
    assert!(turns[0]["coach"].as_str().unwrap().contains("2026-01-01"));
    assert!(turns[1]["coach"].as_str().unwrap().contains("e4"));
    let seek = |sequence: &str, steps: u32| json!({"Seek":{"card":3,"run":"1","overlay":"1","sequence":sequence,"steps":steps}});
    let frame = call(4, seek("1", 2)).await.unwrap();
    assert!(matches!(frame.result,CoachOutcome::Frame {san,..} if san=="e5"));
    assert!(matches!(
        call(5, seek("1", 0)).await.unwrap().result,
        CoachOutcome::Stale
    ));
    assert!(matches!(
        call(6, seek("2", 0)).await.unwrap().result,
        CoachOutcome::Restored
    ));
    service.coach.reset().await;
    assert!(matches!(
        call(7, seek("3", 1)).await.unwrap().result,
        CoachOutcome::Stale
    ));
    let view = db.workspace(None).await.unwrap().view.unwrap();
    assert_eq!(view.revision, 1);
    assert_eq!(view.children.len(), 1);
    assert_eq!(view.children[0].san.as_deref(), Some("d4"));
    assert!(matches!(
        call(8, json!({"Fork":"1"})).await.unwrap().result,
        CoachOutcome::Stale
    ));
    assert_eq!(db.workspace(None).await.unwrap().view.unwrap().revision, 1);
    let mut fork = input(9, 1, json!({"Fork":"1"}));
    fork.branch = Some("1".into());
    fork.library = (initial + 2).to_string();
    let fork = service.turn(&db, fork).await.unwrap();
    assert!(matches!(fork.archive,Some(Archive::Saved{turns,..}) if turns.len()==1));
    let mut resume = input(10, 2, json!({"Resume":"1"}));
    resume.library = (initial + 3).to_string();
    let resumed = Service::default().turn(&db, resume).await.unwrap();
    assert!(matches!(resumed.archive,Some(Archive::Saved{turns,..}) if turns.len()==2));
}

#[test]
fn desktop_coach_cancel_is_scoped() {
    let host = Host::default();
    let token = CancellationToken::new();
    *host.active.lock().unwrap() = Some(Active {
        session: "main".into(),
        request: 3,
        stop: token.clone(),
        events: vec![],
    });
    let mut events = vec![];
    host.control(&input(2, 1, json!("Cancel")), &mut events);
    assert!(!token.is_cancelled());
    host.control(&input(3, 1, json!("Cancel")), &mut events);
    assert!(token.is_cancelled());
}

#[tokio::test]
async fn desktop_coach_lesson_checks_wait_before_revealing_or_submitting() {
    let dir = tempfile::tempdir().unwrap();
    let db = Library::open(dir.path()).await.unwrap();
    let game = OnlineGame::prepare(
        Platform::Lichess,
        "Bob",
        "example",
        "[White \"Alice\"]\n[Black \"Bob\"]\n\n1.e4 {secret} 1-0",
    )
    .unwrap();
    db.save_online(&game).await.unwrap();
    db.workspace(Some((
        0,
        game_library::BoardAction::Open {
            game: 1,
            record: None,
        },
    )))
    .await
    .unwrap();
    let path = dir.path().join("stockfish");
    fs::write(
        &path,
        r#"#!/bin/sh
while read -r line; do
 case "$line" in
 uci) echo 'id name Stockfish integration'
 echo 'option name Hash type spin default 16 min 1 max 512'
 echo 'option name Threads type spin default 1 min 1 max 16'
 echo 'option name MultiPV type spin default 1 min 1 max 3'
 echo uciok ;;
 isready) echo readyok ;;
 position*e2e4) move=e7e5 ;;
 position*) move=e2e4 ;;
 'go nodes 20000') echo "info depth 3 multipv 1 score cp 10 nodes 99 pv $move"
 echo "bestmove $move" ;;
 quit) exit 0 ;;
 esac
done
"#,
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let service = Service::default();
    let select = serde_json::from_value(json!({"session":"main","request":"choose","revision":"1","action":{"Select":{"english":false}}})).unwrap();
    assert!(matches!(
        service.execute(&db, &select, async { Ok(path) }).await,
        Ok(crate::analysis::EngineResult::Selected)
    ));
    {
        let selected = service.selected.lock().await;
        db.review_pass(
            1,
            &selected.as_ref().unwrap().queue,
            analysis::Pass::Quick,
            Default::default(),
            20_000,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    }
    let ply = &db.review_report(1).await.unwrap().plies[0];
    let mut start = input(
        1,
        1,
        json!({"Guide":{"Start":{"record":"1","node":format!("s:{}",ply.after),"checkpoint":ply.checkpoint.unwrap().to_string()}}}),
    );
    start.library = db.summary().await.unwrap().revision.to_string();
    let wire = serde_json::to_value(service.turn(&db, start).await.unwrap()).unwrap();
    let question = &wire["result"]["Lesson"];
    assert_eq!(question["stage"], 0);
    assert!(question["hint"].is_null() && question["feedback"].is_null());
    assert!(!wire.to_string().contains("secret"));
    let update = |n, wait: &str, stage, step: Value| {
        let mut i = input(
            n,
            1,
            json!({"Guide":{"Update":{"wait":wait,"stage":stage,"step":step}}}),
        );
        i.branch = Some("1".into());
        service.turn(&db, i)
    };
    assert!(matches!(
        update(2, "9", 0, json!("Hint")).await.unwrap().result,
        CoachOutcome::Stale
    ));
    let hint = update(3, "1", 0, json!("Hint")).await.unwrap();
    assert_eq!(
        serde_json::to_value(hint).unwrap()["result"]["Lesson"]["hint"],
        "e2"
    );
    let play = json!({"Try":"e2e4"});
    assert!(matches!(
        update(4, "1", 0, play.clone()).await.unwrap().result,
        CoachOutcome::Stale
    ));
    let answer = serde_json::to_value(update(5, "1", 1, play).await.unwrap()).unwrap();
    let comparison = &answer["result"]["Lesson"]["feedback"];
    assert_eq!(comparison["trial"]["frames"][0][0], "e4");
    assert!(comparison["accepted"].is_null());
    assert_eq!(db.workspace(None).await.unwrap().revision, 1);
    // A new host has neither selected engine nor in-memory wait handle.
    let service = Service::default();
    let mut resume = input(6, 1, json!({"Resume":"1"}));
    resume.library = db.summary().await.unwrap().revision.to_string();
    let resumed = serde_json::to_value(service.turn(&db, resume).await.unwrap()).unwrap();
    assert_eq!(resumed["result"]["Lesson"]["revision"], "2");
    assert_eq!(resumed["result"]["Lesson"]["stage"], 1);
    assert_eq!(resumed["result"]["Lesson"]["feedback"], *comparison);
    let mut save = input(
        7,
        2,
        json!({"Guide":{"Update":{"wait":"1","stage":1,"step":{"Save":"Check replies"}}}}),
    );
    save.branch = Some("1".into());
    save.library = db.summary().await.unwrap().revision.to_string();
    assert!(matches!(
        service.turn(&db, save).await.unwrap().result,
        CoachOutcome::Takeaway(_)
    ));
    let mut examples = input(8, 2, json!({"Examples":"Check replies"}));
    examples.library = db.summary().await.unwrap().revision.to_string();
    let wire = serde_json::to_value(service.turn(&db, examples).await.unwrap()).unwrap();
    assert_eq!(wire["result"]["Examples"][0]["origin"], "Player");
    assert_eq!(wire["result"]["Examples"][0]["source"]["node"], "s:1");
    let mut stale = input(9, 2, json!({"Example":"1"}));
    stale.library = "0".into();
    assert!(matches!(
        service.turn(&db, stale).await.unwrap().result,
        CoachOutcome::Stale
    ));
    let mut open = input(10, 2, json!({"Example":"1"}));
    open.library = db.summary().await.unwrap().revision.to_string();
    assert!(matches!(
        service.turn(&db, open).await.unwrap().result,
        CoachOutcome::Restored
    ));
    assert_eq!(db.workspace(None).await.unwrap().revision, 3);
}
