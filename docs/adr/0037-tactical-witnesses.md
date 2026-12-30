# 0037 · Accepted · Tactical candidates and searched replies

CHESS_KNOWLEDGE requires a legal witness for material claims. In `board-v3`,
`chess-knowledge` derives candidates for both sides from `chess-core`
placements. Their keys include a source and ordered participants. The
affected side owns the source, including the vulnerable piece for hanging
material. Pinned pieces still contribute geometric attacks.

- A fork attacks two or more enemies. A hanging non-king has an attacker
  and no geometric defender. An overloaded piece is the only defender of
  at least two attacked friendly non-kings.
- A slider attacks the front of two successive enemy pieces on a ray.
  Higher priority behind gives a possible pin; higher priority in front
  gives a possible skewer. Order: king, queen, rook, minor, pawn. Ignore
  ties and stop at the second occupant.
- A pawn-supported minor piece in the enemy half with no enemy pawn ahead
  on either neighboring file is a strategic outpost candidate. Ignore
  possible file changes and blockers.

The first three changes are the default highlights. Stable ordering favors
material counts, new candidates, occupancy, removed candidates and legal
captures, structure, then other geometry and mobility. The complete diff
remains available. No candidate certifies a tactic.

ENGINE_ANALYSIS requires comparable evidence from one pre-move path.
`analysis` now uses its permitted dependency on `chess-knowledge`. For a
selected node the caller supplies the source-scoped ID and legal history.
`explain` uses pinned review; `explain_replay` uses revalidated review rows
from the trusted cache. Both compare the played PV (possibly constrained)
and the first unrestricted PV from that same history and budget. Omit a
duplicate alternative. The independent resulting-position chart run
cannot extend a short PV.

The run ID and zero-based PV index identify the line for each comparison.
A witness requires at least one searched reply and successful replay of
the entire PV including terminal checks. Report only the mover's change
in material balance at that endpoint (pawn 1, minor 3, rook 5, queen 9).
This includes recaptures and promotions. It makes no claim about forced
gain, compensation, causality or the next ply. Existing grades, engine
scores and stored evidence remain unchanged. No migration or IPC change.
