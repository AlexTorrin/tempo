mod accounts;
mod background;
use desktop::AppInfo;
use library::{LibraryReply, LibraryRequest};
use tauri::Manager;
use tokio::sync::OnceCell;
mod analysis;
use analysis::{EngineInput, EngineReply, Service};
mod board;
mod coach;
mod diff;
mod library;
mod memories;
mod models;
mod review;

#[tauri::command]
async fn model_settings(
    service: tauri::State<'_, Service>,
    input: models::ModelInput,
) -> Result<models::ModelReply, ()> {
    service
        .accounts
        .models
        .handle(&service.accounts, input)
        .await
}

async fn database<'a>(
    app: &tauri::AppHandle,
    cell: &'a OnceCell<adapters::Library>,
) -> Result<&'a adapters::Library, ()> {
    cell.get_or_try_init(|| async {
        let directory = app.path().app_data_dir().map_err(|_| ())?;
        adapters::Library::open(&directory).await.map_err(|_| ())
    })
    .await
}

#[tauri::command]
async fn memory_settings(
    app: tauri::AppHandle,
    input: memories::MemoryInput,
) -> Result<memories::MemoryReply, ()> {
    let cell = app.state::<OnceCell<adapters::Library>>();
    let db = database(&app, &cell).await?;
    let directory = app.path().app_data_dir().map_err(|_| ())?.join("exports");
    memories::handle(db, directory, input).await
}

#[tauri::command]
async fn coach(app: tauri::AppHandle, input: coach::CoachInput) -> Result<coach::CoachReply, ()> {
    let cell = app.state::<OnceCell<adapters::Library>>();
    let db = database(&app, &cell).await?;
    app.state::<Service>().turn(db, input).await
}

#[tauri::command]
async fn stockfish(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    input: EngineInput,
) -> Result<EngineReply, ()> {
    let cell = app.state::<OnceCell<adapters::Library>>();
    let db = database(&app, &cell).await?;
    app.state::<Service>().handle(db, input, window).await
}

#[tauri::command]
async fn local_library(app: tauri::AppHandle, input: LibraryRequest) -> Result<LibraryReply, ()> {
    let cell = app.state::<OnceCell<adapters::Library>>();
    let db = database(&app, &cell).await?;
    let service = app.state::<Service>();
    let _exclusive = if matches!(
        input.action,
        Some(
            library::LibraryAction::Restore { .. }
                | library::LibraryAction::Accounts(accounts::AccountAction::Configure { .. })
        )
    ) {
        let guard = service.selected.lock().await;
        service.coach.reset().await;
        Some(guard)
    } else {
        None
    };
    let mut reply = library::dispatch(db, &service.accounts, input).await?;
    drop(_exclusive);
    reply.restored_engine = service.restore_engine(db, &reply.session).await;
    if let Some(pgn) = reply.pgn.take() {
        let directory = app.path().app_data_dir().map_err(|_| ())?.join("exports");
        let saved = tauri::async_runtime::spawn_blocking(move || {
            library::write_export(&directory, &pgn, "pgn")
        })
        .await;
        match saved {
            Ok(Ok(path)) => reply.exported = Some(path),
            _ => reply.notice = library::Notice::ExportFailed,
        }
    }
    Ok(reply)
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    desktop::app_info()
}

macro_rules! commands {
    ($name:ident => $result:ty, $action:ident ($input:ty) => $reply:ty) => {
        fn main() {
            tauri::Builder::default()
                .manage(OnceCell::<adapters::Library>::new())
                .manage(Service::default())
                .setup(|app| {
                    let file = app.path().app_data_dir()?.join("stockfish.json");
                    app.state::<Service>().preference.set(file).expect("initialize engine preference once");
                    background::launch(app.handle());
                    Ok(())
                })
                .invoke_handler(tauri::generate_handler![$name, $action, stockfish, model_settings, coach, memory_settings])
                .build(tauri::generate_context!())
                .expect("Tempo failed to start")
                .run(|app, event| {
                    if matches!(event, tauri::RunEvent::Exit) {
                        tauri::async_runtime::block_on(async {
                            let service = app.state::<Service>();
                            service.accounts.close().await;
                            service.coach.reset().await;
                        });
                    }
                });
        }

        #[test]
        fn bindings_match() {
            use ts_rs::{Config, TS};
            let _: fn() -> $result = $name;
            let config = Config::default();
            let types = [
                memories::MemoryInput::decl(&config),
                format!("export {}", memories::MemoryAction::decl(&config)),
                format!("export {}", memories::MemoryScope::decl(&config)),
                format!("export {}", memories::MemoryReply::decl(&config)),
                memories::MemoryRow::decl(&config),
                memories::MemorySource::decl(&config),
                memories::Provenance::decl(&config),
                memories::Style::decl(&config),
                memories::Preset::decl(&config),
                coach::CoachInput::decl(&config),
                format!("export {}", coach::CoachAction::decl(&config)),
                format!("export {}", coach::CoachReply::decl(&config)),
                coach::Event::decl(&config),
                coach::CoachOutcome::decl(&config),
                coach::lesson::Guide::decl(&config),
                coach::lesson::Step::decl(&config),
                coach::lesson::Question::decl(&config),
                coach::lesson::Feedback::decl(&config),
                coach::lesson::LessonLine::decl(&config),
                coach::Archive::decl(&config),
                coach::BranchInfo::decl(&config),
                coach::Message::decl(&config),
                coach::Cue::decl(&config),
                accounts::Site::decl(&config),
                background::Progress::decl(&config),
                accounts::AccountAction::decl(&config),
                accounts::AccountRow::decl(&config),
                accounts::AccountResult::decl(&config),
                models::ModelInput::decl(&config),
                format!("export {}", models::ModelAction::decl(&config)),
                format!("export {}", models::ModelReply::decl(&config)),
                models::ModelStatus::decl(&config),
                models::Route::decl(&config),
                models::Selection::decl(&config),
                models::Preview::decl(&config),
                EngineInput::decl(&config),
                format!("export {}", analysis::EngineAction::decl(&config)),
                EngineReply::decl(&config),
                format!("export {}", analysis::EngineResult::decl(&config)),
                analysis::EngineLine::decl(&config),
                analysis::EngineScore::decl(&config),
                format!("export {}", review::ReviewPass::decl(&config)),
                format!("export {}", review::MoveReport::decl(&config)),
                review::MoveRow::decl(&config),
                diff::Comparison::decl(&config),
                diff::CardEvidence::decl(&config),
                diff::Observation::decl(&config),
                diff::Feature::decl(&config),
                diff::Basis::decl(&config),
                review::Decision::decl(&config),
                review::Point::decl(&config),
                review::Rating::decl(&config),
                format!("export {}", <$result>::decl(&config)),
                format!("export {}", library::InputKind::decl(&config)),
                format!("export {}", library::Source::decl(&config)),
                library::Filter::decl(&config),
                format!("export {}", library::SearchInput::decl(&config)),
                library::GameEntry::decl(&config),
                format!("export {}", library::LibraryAction::decl(&config)),
                board::WorkspaceInput::decl(&config),
                format!("export {}", board::WorkspaceAction::decl(&config)),
                board::WorkspaceNotice::decl(&config),
                board::WorkspaceStep::decl(&config),
                board::MoveEffects::decl(&config),
                format!("export {}", board::WorkspaceView::decl(&config)),
                format!("export {}", board::WorkspaceReply::decl(&config)),
                <$input>::decl(&config), library::Notice::decl(&config),
                library::Outcome::decl(&config), library::Row::decl(&config),
                format!("export {}", <$reply>::decl(&config)),
            ].join("\n");
            let generated = format!(
                "// Generated by Rust. Run just bindings.\nimport {{ invoke }} from \"@tauri-apps/api/core\";\n{types}\nexport const commands = {{ memory_settings: (input: MemoryInput) => invoke<MemoryReply>(\"memory_settings\", {{ input }}), coach: (input: CoachInput) => invoke<CoachReply>(\"coach\", {{ input }}), model_settings: (input: ModelInput) => invoke<ModelReply>(\"model_settings\", {{ input }}), stockfish: (input: EngineInput) => invoke<EngineReply>(\"stockfish\", {{ input }}), {name}: () => invoke<{}>(\"{name}\"), {action}: (input: {}) => invoke<{}>(\"{action}\", {{ input }}) }};\n",
                <$result>::name(&config), <$input>::name(&config), <$reply>::name(&config),
                name=stringify!($name), action=stringify!($action)
            );
            let path = "../src/shared/ipc/generated.ts";
            if std::env::var_os("TEMPO_WRITE_BINDINGS").is_some() {
                std::fs::write(path, &generated).unwrap();
            }
            assert_eq!(std::fs::read_to_string(path).unwrap(), generated);
        }
    };
}

commands!(get_app_info => AppInfo, local_library(LibraryRequest) => LibraryReply);

#[test]
fn reports_native_build() {
    let info = get_app_info();
    assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(info.platform, std::env::consts::OS);
}
