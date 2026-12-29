# 0008 · Accepted · Bounded local library browsing

01B.1 adds a read port owned by game-library and implemented by adapters.
The existing main-window `local_library` command accepts a bounded player
query, kind/result filters and a positive decimal game-ID cursor. Rust exports
the transport types. No SQL, path or executable extension crosses IPC.

The read transaction returns totals, the append-only import revision and at
most 25 canonical games, newest ID first. Fetch one extra row to establish a
next cursor; subsequent pages use `id < cursor`, not offset. A fresh search or
import resets pagination. Concurrent appended imports do not shift an existing
page. A browse after a write is a separate read snapshot: import diagnostics
describe that write, while totals and entries describe the current read.

Search uses normalized identity player names, Unicode lowercase and collapsed
whitespace, with literal substring matching (not SQL LIKE). Result and kind
are exact filters. Display original tags from the earliest accepted source
record, with empty values for absent metadata; do not invent players or dates.
Display fields are capped at 256 characters with an ellipsis; full tags remain
in the immutable source.
Canonical game rows prevent duplicate imports from multiplying search results.
Ambiguous candidates remain separate and labelled. Source blobs and trees are
never changed. No schema migration is necessary for this read-only slice.

Database invariant: preserve immutable source records. Architecture invariant:
React uses shared/ipc and adapters implement the domain read port. Security
invariant: bounded input/output and inert imported strings. Design invariant:
localized labels, keyboard controls, visible loading/failure/empty states.
Plugin SDK invariant: no imported text is interpreted as HTML or registration.
Tests exercise these invariants and reject malformed queries before writing.
Only matched current responses may replace the view; failures hide obsolete
entries while retaining the import draft and query for retry.
