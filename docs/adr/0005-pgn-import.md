# 0005 · Accepted · In-memory PGN import

`game-library::parse_pgn` accepts a file label and UTF-8 text. It never opens a
path. Borrow the original batch and disjoint record slices, including separators,
so even rejected games retain their exact source. The future storage adapter
must persist the original bytes separately from the normalized tree.

Use the prescribed pgn-reader behind the game-library facade. Frame records
before visiting them so an illegal variation cannot abort the next record.
Check the source tokens alongside callbacks because the reader skips unknown
movetext. Standard PGN blank lines after movetext and new tag sections delimit
records. A brace comment can span blank lines; if a later closing brace exists,
its contents take precedence over apparent game boundaries. Missing termination
markers are tolerated for fragments; contradictory results are rejected.

Only chess-core resolves legality and produces canonical notation and snapshots.
Index zero is the supplied root, without invented history. Each variation starts
at the previous move's parent; closing it restores the suspended cursor. Ordered
children retain distinct occurrences. Indices are temporary, not database IDs.
Comments, glyphs and results are data, never authority for commands, evaluations
or grades. Semicolon comments and exact annotation placement remain in raw text.

Limits: 4 MiB UTF-8 and 1,024 records per batch, 50,000 attempted moves across
records, 10,000 plies per line, 32 nested variations, 256 tags and 10,000
annotation callbacks per record. Size/count failures reject the batch; replay
failures reject the affected record with file, one-based game and root-relative
ply (zero for headers). Exhausted move budget also affects subsequent records.

Dependency policy owner: Tempo maintainer. Limit the GPL-3.0-or-later exception
to pgn-reader 0.30.0, the TECH_STACK parser from the same upstream project as
shakmaty 0.31.0, under the same distribution obligations recorded in ADR 0004.
Remove on replacement and re-review before any upgrade. No global GPL allowance.
