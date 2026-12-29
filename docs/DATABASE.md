# Durable data
Use an app-data SQLite file, foreign keys on every connection, WAL, bounded busy timeout and transactional versioned migrations. Use stable IDs and UTC instants. Keep original input immutable. Back up through SQLite online backup, verify a restore to a fresh location before replacing data.

| Aggregate | Keys and invariants |
|---|---|
| profile, accounts | one player, unique platform + stable external ID or normalized username, original casing preserved |
| imports, games, account_games | raw source blobs with digest, normalized game, unique platform + external game ID, unique account/game/color linkage |
| nodes, positions | game, parent, branch, ply, UCI, SAN, FEN, source, ordered children, position lookup key with equality check |
| runs, results | engine and weights identity, config, history key, limits, completed depth/nodes, MultiPV, score kind, perspective, lines, algorithm version |
| features, grades | before/after node and run references, evidence, extractor and classifier version |
| sessions, messages, board_snapshots | branch parent, selected node, orientation, revision, annotations, exercise state |
| memories, evidence, notes | scope, provenance, confidence, game/node refs, revisions, deletion state, FTS5 index |
| jobs, sync_cursors | durable state, unique idempotency key, retry deadline, checkpoint per account |
| later | review events, FSRS cards, repertoire edges, rating cohorts, lesson plans, device change log |

Same game between two owned accounts yields one game and two perspectives. Count once in library, explicitly label perspective in stats. For offline PGN dedup use normalized players, date, initial position, legal move sequence and result. Flag ambiguous collisions. Preserve different annotations. FEN without history is a study, not a played game. Reject illegal imports with file, game and ply diagnostics, retain valid neighbors.
Sync only finished games. Lichess user game export with cursor overlap and Chess.com monthly archives with current-month refresh. Serialize per host, honor Retry-After, back off on 429, persist cursor after durable writes, resume after cancellation. Manual sync plus configurable scheduling. Export PGN with optional comments and full backup separately. Never silently lose a branch on export.
