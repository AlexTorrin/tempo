fn main() {
    let manifest =
        tauri_build::AppManifest::new().commands(&["get_app_info", "local_library", "stockfish"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("Failed to build Tempo");
}
