# 0035 · Accepted · Replay and board facts

When a caller asks what changed at a node, it supplies the source-scoped
pre-move node ID, its replayed `GameLine` and a proposed UCI move. The
caller owns the ID-to-path association. `chess-knowledge::compare` checks
the current node for automatic endings, then plays on a copy through
`chess-core`. Both snapshots come from this path. No imported annotation
or second caller-supplied FEN can describe the resulting position.

- ARCHITECTURE: `chess-knowledge` depends only on `chess-core`. Shakmaty
  stays private. The architecture fixture rejects a renamed engine edge.
- ENGINE_ANALYSIS: the core checks history before exposing playable choices.
  Fivefold repetition blocks comparison even if the board allows moves.
  The result has no grade, score, recommendation, witness or engine run.
- CHESS_KNOWLEDGE: an attack includes the first blocker, even for a pinned
  piece. A friendly blocker gives a geometric defense. Legal capture facts
  come from the actual move generator for the side to move. The pin pair
  and Nf3 fixtures guard against inferring a recapture or a pawn win.

`board-v1` uses algebraic squares and case-sensitive FEN piece symbols.
The key encodes kind, pieces, coordinates and affected side (the actor
for relations). The ordered diff includes only changed keys. Its composite
ID adds extractor version, node ID and canonical move to distinguish
alternatives in one source tree. Scope it to that tree and revision.

Material counts pieces by symbol, including kings. Absent symbols count
as zero. Relations have value one when present. Mobility counts UCI
choices, including each promotion separately. Automatic endings give zero
choices. Missing off-turn mobility and captures are unobserved: changes
of turn alone cannot establish that a piece became more mobile or safe.
En passant records both the UCI destination and actual victim square.

These are transient Rust values. No migration, IPC or UI is involved.
Structural features and tactical evidence remain separate 05A slices.
