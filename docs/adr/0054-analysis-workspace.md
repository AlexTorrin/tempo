# UX.3.6 · Analysis opens first

The owner reported that navigation scrolled through a single long page.
This supersedes ADR 0043 and DESIGN_SYSTEM sections 1, 3, 6 and 9 where
they specify that layout, the visible hypothesis legend and the flip button.

- `app` selects Analysis first. Games contains the library, import, accounts
  and the return to the unsaved board. Opening a game selects Analysis.
  Coach contains saved dialogues, examples and account requests. Settings
  owns the theme switch. Preserve board state between sections.
- `pages/games` puts the fixed-height chat below the board and the selected
  move comment below move history. Keep branch shape and accessible origin
  in history. Show the visible hypothesis label with the selected move.
  Retain UCI input and the comparison and lesson controls.
- ARCHITECTURE: the desktop host replays the acknowledged path with
  chess-core, verifies the resulting FEN, undoes one ply and asks
  chess-knowledge for its changes. Generated `WorkspaceView.effects` is
  null for roots or failed replay. It contains aggregate changes in the
  mover's geometric attack counts, immediate pawn cover lost, the moved
  piece's targets and support, and legal captures of that piece. No storage
  change. These observations describe potential trade-offs; they cannot
  establish intent, a forced gain, a grade or a best move.
- PLUGIN_SDK: the two local chat questions use only the displayed move's
  effects and create no tool or provider requests. Only a verified coach
  card at the current revision supplies a suggested continuation. Imported
  comments and archived turns remain inert text.

Check `cargo test -p desktop`, board Vitest and Playwright, and `just check`.
Test e4 and Home for comment changes, an illegal move, saved dialogue
recovery, settings-only theme controls and the absence of page overflow
at 1280 × 900. Short and narrow windows can still scroll.
