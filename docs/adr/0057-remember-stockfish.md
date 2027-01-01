# UX.3.10 · Remember Stockfish and play a line

This amends ADRs 0015, 0053 and 0056.

- DESIGN_SYSTEM and PLUGIN_SDK: each row is one keyboard-accessible button.
  It submits the first UCI move through the existing revision-checked `Play`
  action. Board input locks also disable the buttons. The workspace resolves
  the move to an existing child or a hypothesis through chess-core. No new
  tool permissions, arbitrary UCI commands or bulk variation writes.
- SECURITY and ARCHITECTURE: the native prompt authorizes remembering the
  canonical path and the embedded-weights queue's executable digest.
  Desktop Rust replaces `stockfish.json` atomically in local app data.
  On the first successful library request of a session, rebuild the pinned
  queue only if the canonical path and digest still match. Missing, malformed
  or changed selections require the native prompt again. The generated
  `LibraryReply.restored_engine` carries only the session selection ID.
  Explicit replacement takes precedence. Restoration starts no search.
- DATABASE: machine-specific trust stays outside SQLite and its backups.
  The local user must protect the app-data and executable directories;
  concurrent file replacement and malicious profile edits are outside
  this trust model. The switch and resource limits remain session-only.

Regression checks: desktop tests cover successful restoration, altered or
missing executables and malformed preferences. Vitest checks the submitted
UCI and cancellation. Linux smoke plays a row on the temporary board and
requests five lines after relaunch without opening the picker.
