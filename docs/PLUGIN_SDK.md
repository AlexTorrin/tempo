# Chess-only extension SDK v1
Build-time registration. Tool manifests declare stable namespaced ID, version, input/output schemas, required capability, timeout, read/write semantics and retry policy. UI manifests map a versioned payload to a bundled React component, text fallback and disposal handler. Skills combine instructions and allowed tools. Reject duplicate IDs, denied capabilities and unsupported versions. Never evaluate model-generated scripts, HTML or imports.

| Tool | Required input | Result |
|---|---|---|
| board.snapshot | revision | game, source record, typed node, revision and canonical FEN |
| games.search | host account scope, filters, cursor where applicable | IDs, summaries, next cursor where applicable |
| board.open | host selection, gameId, recordId, sourceNodeId, revision | authoritative snapshot |
| analysis.compare | nodeId, legal candidate, budget | jobId or evidence IDs |
| knowledge.diff | nodeId, childId | facts and witnesses |
| board.annotate | snapshotId, factIds, lineIds | overlay ID |
| board.play | snapshotId, lineId, step count | preview cursor |
| lesson.await_move | snapshotId, exerciseId | durable wait token |
| notes.save | nodeId, text, idempotency key | note ID |

04B.2 implements `games.search` with `{"filter":"lastRapidLoss"}`.
The host supplies an account ID or requests unambiguous resolution. This
filter returns one summary or null without pagination. Retain the selection
in the host session for `board.open`; use `rootId` as `sourceNodeId` to
open the initial position. See ADR 0031 for metadata and revision rules.

Example UI payload
```json
{"type":"tempo.position-diff","version":1,"sessionId":"s1","revision":7,"nodeId":"n5","factIds":["f9"],"lineIds":["pv2"]}
```
Resolve IDs against the same snapshot. Server checks the authorized session. Hover previews are temporary. Board input emits move_attempted with from, to, promotion and revision. Validate in Rust before accepting. A stale event leaves the board untouched. Additional views include mini boards, comparison, exercises, charts, variation trees and review cards.
