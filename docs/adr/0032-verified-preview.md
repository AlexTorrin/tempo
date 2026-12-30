# 0032 — Verified line preview

Accepted for 04B.3.

- Runtime and security: the host selects one completed, unrestricted run,
  pinned queue, settings and node budget. Model input can reference that
  run and a one-based PV. It cannot supply moves, arrows or engine settings.
- Database and memory: `adapters` reads the current workspace and checksummed
  run in one SQLite transaction. Compare game, record, typed node, revision
  and canonical FEN to the host snapshot. Preserve the exact source occurrence
  even when multiple positions have the same FEN.
- Analysis: replay the full history with chess-core and check compatibility
  through `engine::Replay` and `Queue::matches_run`. This rejects different
  histories, constrained searches, wrong builds, settings and budgets.
  Derive every SAN, UCI and frame from legal moves before publishing an arrow.
- SDK and architecture: `plugins` grants annotation and playback separately.
  One registry owns one session and at most one temporary line of 256 plies.
  Each successful operation advances the preview sequence once. Reject gaps,
  duplicates and obsolete overlays; never retry automatically. Recheck the
  workspace on each seek. Step zero retires the overlay. No workspace writes,
  new hypotheses, persisted annotations or schema changes.

The host must discard the session on profile restore or scope/engine change,
and suppress obsolete replies by session, sequence and board revision. After
navigation, display the new workspace instead of restoring an old preview.
Transport and desktop rendering follow in 04B.5.
