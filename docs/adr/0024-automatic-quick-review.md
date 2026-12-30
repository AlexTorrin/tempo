# 0024 · Automatic quick review (03B.2)

Accepted. A new game with moves queues one local quick pass. Desktop dispatch,
pause and shutdown follow in 03B.3.

- DATABASE: both import paths write the job in the source transaction.
  Migration 0010 leaves existing games alone. The first immutable record of
  each game identifies the mainline even after completion removes the job.
  Duplicate sources, annotation changes and overlapping accounts cannot
  requeue it. Reviews remain scoped to that first source. Matching-schema
  restore copies pending jobs and deadlines alongside review checkpoints.
- ARCHITECTURE: the SQLite adapter selects one due game per tick. The scheduler
  supplies the same bounded retry policy as sync. A shared Library admits one
  tick at a time. The desktop must drain before restore or engine replacement.
  Multiple desktop processes sharing a profile remain unsupported.
- SECURITY and ENGINE_ANALYSIS: dispatch requires the desktop's shared pinned
  queue, settings and node cap. Quick passes run at background priority.
  Cancellation, preemption, busy or invalid configuration leave work due.
  Other failures defer the game for one minute, doubling up to an hour.
  A process exit before acknowledgement leaves the job pending. Replaying a
  completed pass can acknowledge it without writing another comparison.
- CHESS_KNOWLEDGE: ADR 0018 replays legal source moves and validates checkpoint
  evidence before reuse. Annotations, hypotheses and side branches cannot
  direct search or supply results. Incomplete searches leave the ply pending;
  missing WDL still gives no verified grade.
