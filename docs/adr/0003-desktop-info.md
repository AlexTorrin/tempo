# 0003 · Accepted · Desktop metadata

Settings calls `shared/ipc` → generated `get_app_info` → the desktop composition root. Cargo supplies the package version (also the Tauri version); Rust supplies the target OS. This immutable query has no session, revision or event stream. Only the local main window receives its permission. It grants no plugin capability.

The Tauri 2 line of tauri-specta was at 2.0.0-rc.30. Use stable ts-rs and one Rust registration macro for the zero-argument command and typed TypeScript invocation. Revisit before adding parameterized commands. Desktop owns the Prettier exclusion for `generated.ts` until the exporter emits compatible formatting. Rust compares the exact file; ESLint and TypeScript still check it.

The shell keeps navigation and theme in React, and remembers only the split width in WebView storage. An empty library shows no synthetic records. A failed request exposes localized retry and leaves navigation usable. The shell tests exercise the generated invocation, empty state and keyboard recovery. Rust checks metadata and contract drift.
