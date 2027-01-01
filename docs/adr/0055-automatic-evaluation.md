# UX.3.8 · Opt-in position evaluation

The owner requested a toggle to evaluate each move or loaded position.
This extends ADR 0053 to unsaved boards for single-position searches only.

- DESIGN_SYSTEM: the switch lives in the evaluation strip. The Stockfish
  session starts with it off and retains it across tabs. Enabling without
  a trusted selection opens Settings. Analysis waits 160 ms for a stable
  position, uses the session limits, and suppresses automatic requests
  during coach previews, lessons, unavailable boards and hidden tabs.
  Stopping cancels pending automatic work; a completed score remains
  valid until the position changes. Manual search and review stay explicit.
- ARCHITECTURE and PLUGIN_SDK: `pages/games` uses the generated Stockfish
  command with the acknowledged revision. Ignore obsolete request IDs,
  cancel on navigation, and retry only a busy worker with bounded delays.
  No new tool grants or model calls. The desktop host checks the revision
  before and after the search and replays the full legal path in Rust.
- SECURITY and ENGINE_ANALYSIS: both paths share the pinned executable,
  resource limits, cancellation and UCI evidence checks. Only completed
  iterations supply a score with an explicit side and separate mate units.
- DATABASE: saved positions use the existing history-sensitive cache.
  Unsaved positions bypass cache reads and writes on the same queue.
  `Complete.id` is null for transient evidence, so it cannot identify a
  durable run. Reports, comparison and lessons still require saved sources.

Check `just check`. Vitest covers delayed replies, busy recovery, navigation
and switch cancellation. Linux smoke uses a local scripted UCI executable,
checks the root and e4 scores, history and zero pre-save engine rows.
