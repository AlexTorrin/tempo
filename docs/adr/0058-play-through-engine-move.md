# UX.3.11 · Play through a selected engine move

The owner clarified ADR 0057: each SAN move is a separate button. Activating
one submits the UCI prefix through that move. Scores have no click action.

- ARCHITECTURE and PLUGIN_SDK: the generated workspace action `PlayLine`
  uses the same revision guard as `Play`. No new plugin capability.
  IPC accepts 1–256 moves with the existing per-move byte limit.
- DATABASE and SECURITY: reuse the single-move chess-core validation and
  child lookup at each ply. Only new hypotheses are added. Use a staged
  temporary board or a SQLite savepoint so a rejected suffix leaves no
  partial variation. A successful action advances the workspace once.
- DESIGN_SYSTEM: each move has its own hover and keyboard focus. The board
  and evaluation change together at the selected ply. History retains
  intermediate moves for normal backward navigation.
