# 0034 — Desktop coach session and playback

Accepted for 04B.5.

- Architecture and SDK: the main window sends typed intents to `coach`.
  Rust owns one serial runtime session, grants five v1 tools and binds
  the connected account ID. New turns carry increasing request IDs and
  the expected workspace revision. Seeks also identify the originating
  card request, run, overlay and preview sequence. Only PV 1 is exposed.
  Never retry a write automatically.
- Runtime and security: hold the engine selection lock during a turn.
  Opening a loss needs no engine. Explanation uses the same window's
  pinned queue (one thread, 16 MiB, 20,000 nodes) and optionally the
  configured loopback explanation route. A missing or busy model leaves
  the verified line available. Never dispatch to a paid route. Expose
  only localized prompt choices and redacted activity.
- Transport: progress and cancel target the active window session and
  request. Poll every 400 ms for a complete activity snapshot; accept
  longer snapshots and replace with the final reply. Ignore late replies.
  On interrupted navigation reread the workspace if the commit is uncertain.
  Cancel and drain on shutdown.
- Database and memory: `board.open` commits the selected source through
  the library. Every preview frame comes from runtime replay against that
  exact occurrence. Never persist preview moves or dialogue. Reset the
  session on restore, account configuration, scope or engine replacement.
  No new schema or durable owner.
- Design: keep the latest five exchanges in the Games workspace across
  Settings visits. Show the verified arrow and SAN/UCI equivalent on the
  primary board. Disable editing during playback. Escape and the restore
  button request step zero. Drop the overlay on navigation or stale data.
