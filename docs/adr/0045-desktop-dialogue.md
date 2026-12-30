# 0045 · Desktop dialogue history

Accepted for 06A.4. Supersedes the transient dialogue rule in ADR 0034.

- Architecture and SDK: extend the existing main-window `coach` command
  with History, Resume and Fork. The window sends its request ID, session,
  board and library revisions and optional branch ID. Desktop calls the
  memory session port on `Library`. History is a host action and grants
  no new agent capability.
- Database and memory: reuse migration 0012 and ADR 0042. A successful
  rapid-loss opening or verified explanation starts a branch or appends
  to the selected one. Save the actual workspace occurrence, including
  orientation. For an opening use the revision returned by `board.open`.
  The tool and archive writes are separate commits. A conflict or failed
  save leaves the tool result available with a warning. Never retry a write
  automatically. A lost response can mean a committed exchange; inspect
  history before retrying.
- Runtime and security: Rust constructs plain display text in the selected
  language from typed results. The local database and backups are unencrypted.
  Exclude activity, playback, errors and private prompts. No replay of
  archived text as instructions, evidence or live annotations. Resume and
  fork invalidate playback and reacquire the position without a provider
  or selected engine.
- Design: explicit resume keeps the most recent workspace cursor intact on
  startup even if the player moved after the last answer. Show branches by
  last use and the newest exchange first. A fork includes the selected reply.
  New conversation detaches the current branch; the next successful answer
  creates a new one. Account changes and backup restore clear the selection.
  General workspace layout and playback changes remain in UX.2.
