# 0006 · Accepted · Transactional local imports

`game-library` owns `Import::prepare`, the offline identity rules and the
`LibraryStore` port. `adapters::Library` implements the port with SQLx and
bundled SQLite. A future desktop command supplies the trusted app-data directory;
the database name is fixed (`tempo.sqlite3`). The source label is opaque data,
never a path. This slice does not change IPC, UI or account ownership.

## Input and ownership

- PGN uses the bounded parser from ADR 0005. Manual input is whitespace-separated
  SAN from the standard start. A standalone FEN creates a study with one root.
  Only chess-core validates moves and positions. No analysis is inferred.
- Keep original UTF-8 bytes in an immutable import blob with SHA-256, source
  label, format and UTC creation time. Records reference byte ranges including
  separators. Rejected records retain their ordinal, reason and root-relative
  ply without allocating a game. Reject empty or over-limit batches before I/O.
- Each accepted source record owns its own ordered tree, comments, glyphs and
  original tags. Nodes link to the game and source through the record. A
  composite foreign key keeps parents in the same tree. Positions are shared
  only after both the lookup digest and complete canonical FEN match. IDs are
  local SQLite integer primary keys. Imported strings grant no capabilities.

## Duplicate policy

Exact retries of the same format, label and bytes reuse the import and stable
game IDs. An identical record in another import reuses its game after a byte
comparison. Otherwise compare normalized white and black names (lowercase,
collapsed whitespace), date with dot separators, initial FEN, mainline UCI
sequence and result. Only merge a single match with both names, a full numeric
date, a finished result and identical normalized event, site and round. Other
matches get a separate game with a persistent candidate link for review.
This intentionally favors review when metadata is missing. Annotated copies
cost extra storage so the original versions remain independently replayable.

## Atomicity and recovery

Use embedded versioned SQLx migrations, WAL, foreign keys on every connection
and a three-second busy timeout. `BEGIN IMMEDIATE` serializes duplicate checks
and writes across pools. A database failure rolls back the entire batch;
per-record chess errors still allow valid neighbors to commit. Migration drift
fails opening the database. Never reset it automatically. The owner must use
the future online backup/restore flow (01B) before replacing live data.
