# 0033 — Host-directed coach turns

04B.4. `agent-runtime` owns a serial session. The desktop supplies a typed
intent, locale, account scope, grants and monotonically increasing request ID.
Consume IDs even on failure. Discard the session on restore or scope changes.

- Runtime: one navigation, explanation or absolute seek per turn. Limit to
  eight operations including model attempts, one plan repair and 60 seconds.
  Drain a started navigation commit. Queue interactive analysis only for
  explanation; navigation works without an engine. Report redacted stages.
- SDK: the registry authorizes each board operation. Preview events carry
  the caller's sequence. Never substitute the newest sequence on a retry.
- Memory: reread the exact source or hypothesis on resume and recheck it
  after generation. No durable dialogue yet. A matching FEN alone is insufficient.
- Security: only the configured local explanation route can select a pair
  of localized teaching prompts. Bind the plan to the supplied occurrence
  and line. No arbitrary prose, scores, moves, side claims or tool requests.
  On failure present the verified overlay alone. No persona, PGN annotations,
  account names, paid calls or model text in activity.
