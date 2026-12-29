# 0009 · Accepted · Source navigation and durable hypotheses

## Ownership and protocol

01B.2 extends the game-library facade with a workspace port. Only chess-core
validates FEN/UCI and emits legal moves and canonical SAN. React/Chessground
render the returned FEN and legal destinations, not a local rules engine.
No score, recommendation, grade or tactical-gain inference is returned.

Migration 0002 adds a singleton local review cursor and append-only
`review_nodes`. A cursor selects a source record and either an imported
occurrence (`s:id`) or a user hypothesis (`h:id`). Composite foreign keys
keep parents and selections in the same source. Source trees, raw bytes and
canonical game identity are unchanged. Undo navigates to the parent; it does
not delete an imported move or a hypothesis. Playing an existing continuation
selects its first ordered occurrence instead of duplicating it.

`local_library` remains main-window-only. A request can import or mutate the
workspace, never both. Workspace writes use a separate expected revision
from the append-only import revision, checked inside BEGIN IMMEDIATE. A stale
request returns the current cursor with Conflict and performs no action.
Illegal moves and foreign-source IDs also leave the revision unchanged.
Request/session matching and client generation checks reject obsolete replies.
Reads restore the cursor without changing its revision. Source switching is
explicit and returns to that source's root; reopening the current source
preserves its cursor. Source navigation exposes previous/next record IDs so
duplicate imports with different annotations remain independently accessible.

The view returns the root-to-cursor path and ordered immediate children, not
the entire tree. Bounds: existing 10,000-ply source limit, 50,000 imported moves
per batch,
50,000 added hypotheses per source, 4,096 displayed comment characters and
256 label characters. Full annotations remain in immutable sources. FEN roots
have no fabricated earlier history. One local cursor is not a coach session,
analysis preview, engine history cache or future multiplayer protocol.

## UI and failure behavior

Chessground is a mouse surface; UCI entry, legal-move text, a path selector,
continuation buttons and Left/Right/Home provide keyboard equivalents.
Promotion requires an explicit piece choice or a full UCI suffix. Returned
snapshots include castling/en-passant/counters, not only board placement.
Mouse movement snaps back before the request; only acknowledged FEN is shown.
During a failed bridge call the last acknowledged position remains visible
but disabled until recovery. Input remains available for retry. Hypotheses
are labelled, imported comments are inert text, drawing and premoves are off.
Animation is disabled, including for reduced-motion users. Piece glyphs use
the system font and project-authored CSS; no external artwork is bundled.

Invariants: DATABASE preserves raw input and source occurrences; ARCHITECTURE
keeps legality in chess-core and persistence behind the domain port; SECURITY
bounds input/output and executes no annotations; DESIGN_SYSTEM supplies
localized keyboard/focus/failure states; PLUGIN_SDK resolves IDs and revisions
server-side; ENGINE_ANALYSIS and CHESS_KNOWLEDGE prohibit unsupported claims.
Regression coverage includes positive navigation, invalid/stale/cross-source
actions, promotion/en-passant/castling, rollback/retry, migration and restart.

## Current dependency approval

The owner approved replacing the deprecated package with
`@lichess-org/chessground` **10.5.0** after reviewing the unchanged
GPL-3.0-or-later license and upstream repository. This supersedes the
original pin below. Vite checks the scoped name, exact version and license
and emits the package license and attribution. The board uses the same
factory, legal destination map and base CSS. The workspace protocol, data
ownership, release obligations and requirement to review future upgrades
remain unchanged.

## Original approval (superseded)

The owner explicitly approved **chessground 9.2.1 / GPL-3.0-or-later** in this
continuation after being informed of source-distribution obligations. Pin
exactly that version. No global GPL approval or unreviewed upgrade follows.
Owner: Tempo project owner. Re-review on replacement, version or license change.
The installed npm package includes its LICENSE and TypeScript sources; the
Vite build copies its license and attribution into the desktop distribution.
See THIRD_PARTY.md. Final combined-work distribution licensing, notices and
corresponding-source delivery remain release prerequisites; packaging is off.

The registry marks this package name as unsupported. This slice deliberately
uses the owner-approved pin, not a silent provider/package replacement.
Migration to a maintained package needs a separate compatibility/license review.
