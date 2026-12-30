# 0030 — Session-scoped board snapshot tool

Accepted for 04B.1.

- Plugin SDK: `plugins` owns a closed inventory of compiled tools and generates
  both schemas from Rust. The host grants capabilities when building a registry
  for one authorized session. Reject duplicate IDs, unsupported versions and
  missing grants. Persona, model and import text cannot configure this registry.
- Runtime: the host supplies the session and expected board revision outside
  model arguments. Check these before dispatch and verify the returned revision,
  IDs and canonical position before release. Reads have a deadline and no retry.
  A snapshot describes the transaction's revision; recheck it on subsequent use.
- Memory: preserve the exact game, source record and typed node even for equal
  positions. The adapter calls `WorkspaceStore::workspace(None)` and replays
  history via chess-core. Only the resulting position and references leave
  the tool. A hypothesis has no evaluation authority.

The registry is internal Rust API. Desktop session ownership, event sequencing
and invalidation on restore belong to later integration. No new durable state.
