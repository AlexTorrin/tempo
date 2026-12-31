# UX.3.1 · Stable board and bounded variation history

The owner reported a disappearing workspace on every move and supplied a
Lichess analysis screenshot as the reference for pieces, coordinates, colors,
arrows and notation. This is the first requested remediation. The broader
UX.3 assessment is still open.

## Decision

- DESIGN_SYSTEM: preserve the square, keyboard and UCI inputs, split rail,
  explicit hypothesis labels and local busy states. Use original outlined
  SVG pieces and wood grain, inside coordinates, blue selection and compact
  white/black columns. Keep the existing evaluation strip and coach region.
- ARCHITECTURE: `pages/games` issues revision-guarded actions. The Rust host
  projects `game-library` temporary nodes or the adapter's record-scoped
  source and review nodes into generated `WorkspaceView.variations`. Each
  edge contains the typed parent key, child step and UCI. Order siblings by
  source branch then ID, followed by trials in creation order. The root is
  `path[0]`. No new write action, capability, migration or persisted copy.
- For more than 2048 edges return null, retaining the existing path and
  immediate children. This bounds extra per-request transfer and DOM work;
  last-move shading then falls back to no highlight. Very large trees may
  eventually need a separately paged view.
- `features/board` owns one interactive Chessground instance per mount.
  Update the acknowledged FEN and legal destinations in place, keeping
  ADR 0009's mouse rollback and chess-core authority. No SAN parsing in React.
- PLUGIN_SDK: the verified coach overlay takes precedence over current
  revision Stockfish MultiPV arrows. Draw only the first UCI of each
  completed line or the active coach frame. No speculative suggestions,
  preview cursor writes or new analysis runs.

## Verification

On the temporary board play e4, Home, c4. Both choices remain clickable;
the same board element survives moves and illegal input. Open a saved game,
run Stockfish with two variations, check the two arrows, then flip and
check stale arrows disappear. Request a verified coach line, step and
dismiss with Escape. Compare with the owner's workflow before accepting UX.3.
