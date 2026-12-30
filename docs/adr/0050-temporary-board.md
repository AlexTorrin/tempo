# ADR 0050: Session-local temporary board and explicit library save

Status: accepted for UX.2.5.1 (Rust facade only).

## Context

DESIGN_SYSTEM section 4 and ADR 0043 require a starting-position board
without silently creating a library game. A temporary move must not borrow a
source occurrence ID, mutate an imported tree or acquire an engine score.
DATABASE requires complete branch preservation and transactional imports.
SECURITY requires bounded untrusted input and host-owned capabilities.

## Decision

`game-library::TemporaryBoard` owns a bounded legal tree, current local node,
orientation and monotonically increasing session-local revision. Only
`chess-core` validates moves and supplies canonical SAN, UCI, FEN and legal
destinations. Local indices are a separate identity domain, never `NodeRef`
or database IDs. Navigation retains branches. Invalid, out-of-range and stale
input cannot mutate the tree or advance its revision. There are no evaluation,
grade or recommendation fields.

The desktop host will own the instance and its session lock. It must not
reconstruct it from React state or imported text. Dropping it discards all
unsaved moves. This increment exposes the real domain and persistence
facades; it does not yet allocate a board in the desktop host.

`Library::save_temporary` is an explicit user operation, not a side effect of
playing or reading. It borrows the board immutably under the caller's lock,
checks its revision, exports every retained branch through the existing
replay-verified PGN exporter and calls the existing transactional `save_at`
under the library revision guard. Only nonempty trees can be saved as games.
The source is labelled `Tempo temporary board`, has unknown players/date and
result `*`, and carries the existing `TempoHypotheses` provenance tag.
It is a user-created line, not a verified played result or engine assessment.
No new metadata inference, account association or evidence is added.

Existing byte/depth/node/ply budgets apply. Variation depth is bounded on
append so retained trees remain exportable; save still refuses the whole
operation if replay or import budgets fail. No partial branch export.

A successful save returns the existing import/game identifiers and decision.
Identical content uses the existing exact-import deduplication. Retrying with
an obsolete library revision returns Conflict, including the current summary;
after refreshing, an identical retry is Duplicate, not another source.
Changing only selection or orientation does not change saved content.
An error retains the unsaved tree for retry. Saving does not select, clear or
rewrite either workspace; opening the saved source is a later explicit host
integration step.

## Consequences and remaining work

No schema, protocol, generated binding or UI changes in UX.2.5.1. The schema
remains version 14, and backups contain only explicitly saved trees.
Existing first-source quick-analysis jobs may be queued **after** explicit
saving, as for any local game; no engine is invoked by this operation.

UX.2.5.2 must add durable default/source selection with migration/restore,
session-safe desktop routing, generated IPC, localized controls and the Linux
acceptance walkthrough. Default/source switches must invalidate obsolete
temporary replies even if a fresh board has an equal local revision. The
host must serialize board mutations and save, and never retry an ambiguous
write automatically. This ADR does not authorize an agent tool or paid call.
