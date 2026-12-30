# 0038 · Accepted · Position Diff from a saved review

The desktop will request one source move using the revision of the open
workspace, record ID, after-node ID and checkpoint ID from the report.
`adapters::Library::position_diff` resolves these in one SQLite read
transaction. The user can keep a different branch or hypothesis open.

- ARCHITECTURE and DATABASE: preserve the cursor and immutable source.
  Follow branch zero by parent links, replay the prefix through chess-core
  and check canonical SAN and FEN through the selected move. Reject a
  different record, obsolete revision or superseded checkpoint. Reuse
  migration 0005; no derived facts are persisted.
- SECURITY: bound traversal to 10,000 plies, ignore imported comments and
  load only the selected checkpoint's checksum-verified runs. Reading a
  comparison starts no process and sends no network request.
- ENGINE_ANALYSIS: analysis returns the assessment in the same Explanation
  as the replayed lines. Verify each run's role, history and budget. A new
  review requires a fresh selection even when the move is unchanged.
- CHESS_KNOWLEDGE: scope facts to the source pre-move node and each move's
  UCI. Keep the witness rules of ADR 0037, including withholding material
  conclusions when the PV has no reply.

The read still loads mainline metadata for the whole record. A snapshot
can become obsolete during delivery. Desktop callers must discard replies
after navigation, restore, report replacement or a newer selection.
