# Linux MVP lesson · 06B.4

## Observable acceptance

Use a local completed rapid-loss PGN or previously synchronized accounts.
Real-account access and paid model requests are not part of this gate.

1. Select a trusted local Stockfish in Settings. Import and open a completed
   PGN in Games. Run a quick review in Analysis. Inspect per-side coverage, the White evaluation chart
   and turning-point buttons; missing WDL remains explicitly unavailable.
2. Keep a hypothesis selected, optionally flip to Black, and ask
   **Почему изменилась позиция?** on a reviewed ply. The lesson shows the
   exact position before that move, hides solutions and waits for input.
3. Enter an illegal UCI move: the same position remains. Request a hint,
   then try a legal alternative. A supported loss of at most 5 percentage
   points is accepted even if the move differs from Stockfish's first choice.
   Missing WDL must not produce a verdict.
4. Compare the played, attempted and engine lines. Step through searched
   replies; a one-ply line explicitly has no verified reply. Return to the
   game with Escape and verify the original hypothesis and orientation.
5. In another lesson, write a takeaway under **Вывод из урока**, then
   **Сохранить вывод с позицией**. It is labelled as the player's note,
   not a detected pattern. The supporting occurrence is the lesson root,
   not the unrelated workspace hypothesis. Repeating the exact save
   acknowledges the same note.
6. Leave the lesson by opening another game (do not explicitly close the
   wait). Restart offline. No engine selection or model is needed for saved
   replay. In **Сохранённые диалоги**, resume that branch: hints and the
   submitted comparison return, bound to the restored board revision.
7. Exit to the original game. In **Предыдущие примеры**, search an exact
   phrase from the takeaway. A missing phrase gives an explicit empty
   result. Follow **Открыть исходную позицию**: verify the source path and
   FEN before the reviewed move. Resume the saved branch to recover the
   original hypothesis. A changed library requires refreshing before opening.
8. Inspect, correct, export or forget the Teaching note in Settings. Existing
   exports and backups are unencrypted copies and are not retroactively erased.

## Executable evidence

`CARGO_NET_OFFLINE=true just check` includes the native Linux walkthrough
in `tools/smoke.py` against the bundled Tauri application and a disposable
profile. The scripted UCI fixture checks Black's e6 d4 against c5 Nf3 after
e4, preserves the c4 hypothesis, saves “Check replies”, navigates away
without closing the wait, restarts without a selected engine, replays the
attempt and opens the linked e4 source occurrence. Fixture scores validate
the protocol only; they are not claims about those moves' chess quality.

Rust tests cover concurrent exact saves, invalid text, pre-submission saves,
revision conflicts, restart, backup restore, stale lesson handles, missing
or corrupt example paths and workspace rollback. Desktop tests exercise a
fresh host without an engine. UI regressions cover inert note text, failed
saves with retained drafts, stale links and request correlation.

## Boundaries and remaining limits

- Database: immutable source moves, foreign-key linked notes and transactional
  revision guards; reuse schemas 0011–0014 without a migration.
- Memory: Teaching scope, player provenance, literal FTS retrieval; matching
  text is not proof of the same position or a recurring weakness.
- Architecture / SDK: React uses generated IPC only; host actions resolve
  IDs authoritatively, with no new model or plugin capability.
- Security: notes and imported text render as text; no network or credentials
  are needed for this lesson replay.
- UI: Russian default and English fallback; local retry/empty/stale states,
  keyboard move input and evidence-only acceptance.
- Saved conversations are limited to 256 exchanges; examples show at most
  50 recent notes. Explicit exit closes the wait; navigating away retains it.
- Lesson replay still requires intact, current review evidence. Refreshing a
  checkpoint can invalidate a wait. Resume first restores the archived
  workspace; any subsequent lesson failure is reported without hiding that
  successful restore.
- This gate does not certify packaging, Wayland, a live model, real-account
  synchronization or other operating systems. Existing UX.2 layout work
  remains separate from the lesson behavior.
