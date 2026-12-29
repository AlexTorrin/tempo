# 0007 · Accepted · Desktop local import

The Games page submits pasted PGN, a user-selected UTF-8 PGN file, a six-field
FEN or whitespace-separated standard SAN through `shared/ipc`. The browser
File object exposes only the selected bytes. Check its size before decoding,
reject invalid UTF-8 and retain BOM and CRLF. Textarea input follows browser
newline normalization. No path, SQL or general filesystem command crosses IPC.

Extend ADR 0003's ts-rs registry with one parameterized `local_library` command.
Generate the request, reply, discriminants and invoke wrapper together; only
expose types consumed by the facade. Tauri grants the command to `main` only.
It resolves the app-data directory, lazily opens the SQLx pool and leaves failed
initialization retryable. The library prepares each import and chess-core alone
validates positions and moves. Rust emits typed outcomes without raw SQL errors.
Plugin SDK invariant: imported text is data; no tool, permission, remote load
or executable UI can be registered through this command.

An absent source reads totals. A write carries the observed revision. With
immutable append-only imports the largest import ID (zero initially) is the
library revision. Exact retries are no-ops. Compare inside `BEGIN IMMEDIATE`;
on conflict return the current snapshot without writing. Return counts from
the same transaction as the write. Revisit the revision before adding edits
or deletes in 01B. Request and session IDs correlate replies; the UI discards
unmatched or obsolete responses. This request/response path emits no events.

Design invariant: visible keyboard focus, localized text feedback, separate
game/study totals, a per-record report and recoverable failure with the draft
preserved. React keeps drafts only in memory. Regression coverage includes
keyboard retries, unknown replies, narrow screens, mixed PGN, stale revisions
and native restart. No engine score or grade is attached to an imported move.
