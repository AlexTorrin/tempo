# 0043 · Accepted · Workspace UI/UX principles

The previous layout stacked Coach, Board, Source actions, Browse, import,
and Accounts in a single 720 px column, and a single global `pending` state
disabled every panel while any request ran. The coach preview replaced the
main board and blocked play. The owner rejected this as inconvenient and
asked for rules before any redesign. This ADR records the confirmed
principles; it changes no runtime, IPC, schema, or evidence behaviour.

- DESIGN_SYSTEM: the workspace is board-first. Left navigation stays as
  implemented (256 px, resizable, persisted). The center column is board,
  evaluation strip, library list, import, and accounts. The right rail is
  360 px, split in half: clickable move list on top, coach with position
  comments below. Analysis details live in the right rail on request.
- DESIGN_SYSTEM: Library, Analysis, and Coach are modes of one workspace
  that preserve board, cursor, orientation, and coach context. Only
  functional modes are exposed; Settings stays a separate page.
- DESIGN_SYSTEM: the primary action in an opened workspace is making a
  move. All current move inputs are retained: drag/click, the UCI form, and
  Arrow/Home history keys outside inputs. The move list replaces the node
  select and the separate branch list as the single history control.
- DESIGN_SYSTEM: import and accounts remain expanded under the board.
  Accepted risk: on short windows the board may scroll out of view. This
  deviation from a board-always-visible rule is deliberate and must not be
  "fixed" by collapsing them by default without a new owner decision.
- DESIGN_SYSTEM: a default board in the starting position is shown when no
  source is open. Its moves form a session-local temporary line, discarded
  on restart, and saved as a game only on explicit request. No evaluation,
  grade, or recommendation appears for a temporary line without engine
  evidence.
- DESIGN_SYSTEM: a coach line is an arrow overlay on the main board. Play
  remains possible during a preview; Escape dismisses it and restores
  focus. Previews never rewrite source, hypothesis, or cursor.
- DESIGN_SYSTEM: busy, error, cancelled, partial, offline, retry, and stale
  states are local to the owning panel. No global pending lock. Stale
  replies are discarded by generation or revision.
- DESIGN_SYSTEM: below 720 px the order is board, moves, coach, then
  library, import, and accounts, with navigation as a compact top row.
- Architecture: these are presentation principles only. Chess legality stays
  in chess-core, evaluation and grades stay engine-evidence-only, and React
  keeps no direct SQL, engine, filesystem, or provider access. The
  follow-up implementation task must keep the generated IPC boundary and
  add positive and failure fixtures for each principle it changes.
- Risks: the half-height coach rail may constrain long dialogues; the
  default board may be mistaken for an imported game until the "temporary
  line" state is unmistakable; analysis-on-request in the right rail may
  hide evidence that was previously under the board. Each is checked by
  the follow-up implementation task, not by this document.
