# 0004 · Accepted · Standard-chess legality facade

## Decision

Implement `chess-core` as a workspace crate with no local business dependencies,
as already permitted by ARCHITECTURE. Keep shakmaty types private. Expose bounded
FEN/SAN/UCI validation, immutable position snapshots, canonical legal move
notation and a reversible manual path. Standard chess only; no variant fallback.

The manual-entry caller supplies untrusted strings to this facade; shakmaty's
legal position and move resolution are authoritative. Rejected moves do not
append history. A FEN root has no invented earlier moves. Repetition counts are
path facts, not automatic draw adjudication. There is no engine score,
recommendation, grade or tactical-gain inference in this contract.

Canonical FEN cannot replace raw import text. The later game-library/import
slice owns immutable source preservation, game/study classification and PGN
trees; the SQLite adapter owns persistence. This slice adds no IPC, database
migration or UI. Do not introduce placeholder repositories or transports.

## Dependency license

The owner explicitly approved using shakmaty under GPL after being informed
of source-distribution implications. Add a cargo-deny exception for exactly
`shakmaty = 0.31.0` and `GPL-3.0-or-later`, not a global GPL allowlist entry.
Owner: Tempo project owner. Rationale: the prescribed TECH_STACK chess-rules
implementation has this license. Remove or re-review this exception when the
dependency is removed or its pinned version changes. Distribution must include
the applicable license, notices and corresponding source on compatible terms;
the project's final distribution licensing must be resolved before packaging.
This decision does not assert that a license audit or packaging is complete.

## Specification invariants and regression mapping

- ARCHITECTURE: legality remains in chess-core, with no infrastructure imports;
  enforced by the existing Cargo graph and negative fixtures.
- DATABASE: a FEN has no supplied move history; canonicalization is separate
  from source preservation. Test a non-start FEN root and undo boundary.
- SECURITY: reject oversized input and hostile non-notation without executing
  or interpreting it; bound path length and test atomic failure.
- CHESS_KNOWLEDGE: snapshots correctly represent castling, en passant and
  promotion. Verify actual resulting boards and immutable earlier positions.
- ENGINE_ANALYSIS: no scores or grades without engine evidence. The public
  facade exposes only legal positions, notation and path facts.

## Acceptance

Positive and failure fixtures plus generated legal-path properties cover SAN/UCI
round trips, replay/undo, special moves, repetition and terminal positions.
This is 01A slice 1, not completion of the parent local-import task.
