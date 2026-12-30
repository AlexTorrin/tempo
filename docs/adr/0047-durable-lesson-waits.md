# 0047 · One active lesson question per dialogue branch

Accepted for 06B.2.

The SQLite review adapter owns the wait and its single submission. Migration
0014 links it to the dialogue head (original board checkpoint) and immutable
move review (question). Dialogue resume restores the source or hypothesis
and orientation. The lesson uses a separate pre-move position throughout;
exit closes the wait without writing to the workspace. Forks share turns
but have independent waits. Appending a turn or starting a replacement
question retires the previous wait and retains its history.

The host must match branch, board revision, wait ID and hint stage before
dispatch. Start also checks the library revision. Hints reveal the verified
first choice's origin, then its UCI. Only chess-core and analysis interpret
moves. PGN comments and dialogue cannot supply solutions. Replay uses the
checkpoint root, budget and checked engine run references. Recompute grades
and witnesses offline; never infer a reply from a one-ply line.

Search runs outside the write transaction. Recheck the board, generation,
branch head, hint stage, checkpoint and evidence before committing. A retry
with the same wait, request ID and UCI returns the saved comparison. A new
trial needs a fresh wait. Cancellation before commit leaves the question
open; exit invalidates pending writes. Each mutation advances the library
revision for restore confirmation. Backups include unencrypted history.
An obsolete review requires a new question. No new IPC or permissions.
