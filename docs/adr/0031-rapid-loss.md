# 0031 — Account-scoped rapid loss and atomic source selection

Accepted for 04B.2.

- Runtime and security: the host selects a connected account by local ID.
  Infer it only when exactly one account is connected. With multiple choices
  ask for clarification even when only one account has a loss. Reject model
  scope overrides. Return references, side and time; omit names and PGN text.
- SDK: `plugins` grants search and navigation separately. Keep the search
  selection in its originating session. Only the matching game and record
  may be opened. Check both the host revision and the durable board revision.
  No automatic retries. Stop and timeout apply until commit starts; drain
  commit and report the resulting snapshot even if cancellation arrives then.
- Architecture and database: `adapters` reads linked online games by account
  color and result in one SQLite snapshot, 128 losses per page. `game-library`
  interprets the first source's PGN tags. Order by UTC start second, then
  higher game ID for ties. Never substitute import time or assume a timezone.
  Reject uncertain classification or a rapid loss without a valid UTC start.
- Estimate duration as base + 40 increments in seconds. Use [480, 1500)
  for Lichess and [600, 86400) for Chess.com. Exclude untimed and daily
  controls. This approximation uses existing imports; provider speed labels
  are unavailable and may differ. No new durable state.
- Memory: retain source occurrence IDs even for identical positions. Within
  one immediate transaction check the library revision, select a source node
  in that record, advance the workspace once and replay through chess-core
  before committing. A corrupt line rolls back. No evaluation is implied.
  The desktop host must discard selections on restore or account scope change.
