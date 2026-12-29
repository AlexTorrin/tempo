# 0014 · Stockfish admission and durable evidence (02A.3)

ARCHITECTURE: `engine` owns admission to its child process and defines the
`Cache` port. `adapters` implements the port on the library pool. This is
local resource arbitration for Stockfish; general job dispatch remains
separate. Callers submit a legal GameLine, options, constraints and target
to clones of one queue per desktop. Keep probes and installation changes
exclusive with that queue. Drain requests before restoring a snapshot.
Desktop composition is deferred to 02A.4.

SECURITY and ENGINE_ANALYSIS: one active child, two FIFO channels of 16
waiting requests each. Reject excess load or settings above the configured
thread and hash totals. Interactive requests take priority and cancel active
background work. Wait for ADR 0013 cleanup before handoff; close the queue
on cleanup failure. Dropping a submit future signals cancellation. Callers
may resubmit cancelled work; there is no automatic resume or fairness
guarantee under sustained interactive traffic. Hashing and SQLite operations
can delay handoff. Once a verified result enters the atomic insert it may
commit even if the caller disconnects.

DATABASE: migration 0004 stores each completed run in a single row with
stable ID, UTC timestamp and exact compatibility JSON. Compare algorithm
and rules versions, ordered SHA-256 digests of the executable and active
external NNUE files, settings and the canonical UCI position/go commands
(full FEN counters, path, budget and ordered searchmoves). Rehash after
search. Trusted local configuration must identify the actual default
networks, or confirm embedded weights covered by the executable digest.
This manifest does not configure Stockfish or detect undeclared files.
Do not use the cache with unknown weights. File hashes detect changes;
they cannot authenticate an installation or prevent concurrent replacement.

Evidence JSON keeps reported engine identity, attempts, settings, root
perspective, completed depth and nodes, ranked scores and full PVs.
Refresh appends; only the newest exact match is considered. Check the
key/value digest, decode, check width, distinct candidates, score ranges
and perspective, and replay lines through chess-core (CHESS_KNOWLEDGE).
Invalid evidence is a miss. No tactical claim or grade is inferred.
Version changes must bump the corresponding key. Full restore replaces
the runs transactionally; ADR 0011 requires same-schema backups. Run IDs
are local to that snapshot. No eviction or cross-profile references yet.
