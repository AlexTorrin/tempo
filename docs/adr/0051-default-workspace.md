# ADR 0051: Default-board desktop workspace and selection

Status: accepted for UX.2.5.2.

## Context and invariants

DESIGN_SYSTEM requires a playable starting board, session-local hypotheses,
explicit saving and persisted default/source selection. DATABASE requires
immutable imported sources and complete transactional saves. ARCHITECTURE and
PLUGIN_SDK require authoritative Rust legality, revision-scoped input and
obsolete replies to leave the workspace untouched. SECURITY does not permit
React or imported content to obtain storage, engine or provider capabilities.

## Ownership and persistence

The desktop composition root's single `Library` owns one mutex-protected
temporary session. This completes ADR 0050's host ownership through its
adapter facade rather than adding an independent parallel desktop store.
All `WorkspaceStore` reads and writes share it. The temporary domain model
remains independent of SQL, Tauri and engine evidence.

Migration 0015 adds `workspace.default_board`, deriving the initial selection
from whether a source was already open. Existing source IDs, hypothesis cursor,
orientation and revision survive upgrade. Selecting Default retains the
remembered source cursor but hides it from all source-based tools and analysis.
Opening that source explicitly restores its own cursor. Opening any source
discards the temporary tree; nothing is merged into imported nodes.

Only selection, orientation and the monotonic workspace revision are durable
before saving. Each successful temporary action advances this metadata revision,
not the library summary revision. Moves, SAN, FEN and local indices never enter
SQLite until explicit save. The common revision orders board replies across
panel lanes and prevents stale source/temporary input from crossing selections.
It is not a game-content write. A fresh process starts with an empty temporary
tree at the persisted orientation when Default was selected.

Changes are staged on a cloned bounded tree under the mutex, then committed to
memory only after the metadata transaction succeeds. A revision mismatch caused
by another pool, source tool or restore discards the obsolete local tree on its
next read. A source-selected state retains no temporary generation. This is a
single-desktop-process workspace, not a shared multi-process temporary editor.

`save_current_temporary` locks the acknowledged session and guards both library
revision and `workspace.revision/default_board` in the same import transaction.
Navigation or restore from other callers cannot turn a temporary save into a
source write. Failure retains the tree. Exact retry uses existing deduplication.
Saving stays on the temporary board; opening the saved library entry is explicit.
New temporary edits are not autosaved.

## Desktop protocol and UI

The existing main-window `local_library` command gains `WorkspaceAction::Default`
and `LibraryAction::SaveTemporary { board }`. `WorkspaceView.temporary` distinguishes
the presentation of a temporary board. `t:<index>` strings are parsed separately
from durable `s:`/`h:` node IDs and accepted only in default mode under the common
revision guard. Temporary presentation has empty game/record/label strings,
not synthetic database IDs. Source controls never consume those empty values.
All contracts remain Rust-generated.

The same Chessground, UCI form, history keys and clickable hypothesis list
render Rust-provided legal facts. Save as game is explicit and unavailable for
an empty tree. RU/EN notices explain lifetime, errors and saving. Import and
accounts remain expanded below the board. Stockfish and coach actions on the
temporary line are deliberately unavailable until explicit save/open; a
localized notice explains this limitation. Global coach history and explicit
source-opening intents remain available on the default board. No evaluation, grade, recommendation,
engine run, account or model request is invented for the unsaved line.

No new command capability or agent tool is granted. Source-only facades return
no board while Default is selected; PGN export also checks this selection.

## Backup, restore and limitations

The existing same-schema online backup includes selection and remembered source,
but never the session-local tree. Restore advances the common revision and
invalidates unsaved content, late inputs and prior save confirmations. Source
validation includes the remembered source even when Default is selected.
As before, incompatible older-schema backups are rejected, not silently migrated.

Tree staging is bounded but clones on workspace reads/writes; large temporary
tree performance remains unmeasured. Restart discards content by design, not an
autosave failure. Automated acceptance is not UX.3 owner usability acceptance.
