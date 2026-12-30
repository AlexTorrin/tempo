# 0041 · Accepted · Scoped memory and dependent summaries

`memory` owns the four scopes, provenance, source identity, validation and
`MemoryStore` port. `adapters::Library` implements the port in migration 0011.
This slice introduces no desktop commands, model access or automatic inferences.

- Architecture: the domain has no SQL or provider dependencies. The caller reads
  a page and supplies its library revision when saving, correcting or forgetting.
  The existing library counter advances in the same immediate transaction, so
  outstanding restore confirmations also expire.
- Database: resolve game, record and source node together. A node foreign key
  recovers all three without duplicating game data. Source moves and analysis
  stay with their existing owners. Hypothesis nodes are outside this port.
  Store review time in UTC seconds. Restoring a compatible backup copies notes
  and edges and rebuilds FTS5 from the live rows.
- Memory: patterns require a source example, sample count, exception count
  and confidence percentage. After 90 days without review, rank them below
  current entries. This initial threshold is a product default. A correction
  becomes a player statement. Dialogue summaries reference 1–32 older entries;
  increasing IDs prevent cycles. Delete the transitive set of dependent
  summaries and their index rows on correction or forgetting. Forgetting
  physically deletes the active row. Previous backups can restore it; this
  operation does not guarantee forensic erasure.
- Security: treat text as data. Bind a quoted FTS phrase (256 bytes maximum),
  restrict scope and optional source, and return at most 50 entries. Notes
  are bounded to 4096 UTF-8 bytes. Text carries no evaluation or tool authority.
  SQLite and its backups are local and unencrypted.
