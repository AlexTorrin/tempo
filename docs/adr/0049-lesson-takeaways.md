# 0049 · Linked lesson takeaways and offline resume

Accepted for 06B.4.

The adapter owns saving a player-authored Teaching note at the lesson's
pre-move source occurrence, not at the separate hypothesis cursor. Saving
requires an active wait and replayable submitted evidence. It does not
promote text to a verified pattern, evaluation or recommendation.

Reuse migration 0011 and its source foreign key, FTS index, correction,
forgetting and backup lifecycle. No new schema is necessary. A serialized
exact retry (same source, text, player origin and scope) reuses the note;
changed text is a new note. An existing exact note can be acknowledged at
an older library revision, but new inserts require the current revision.

Explicit branch resume restores the archived workspace first, then reads
the active wait, hints and submitted evidence without an engine or network.
The host binds the wait to the new board revision. A stale/corrupt lesson
does not hide the successful board restore; report the error and retain the
archive. Closed waits do not resume.

Host-only coach actions search up to 50 recent Teaching notes by literal
FTS phrase across the library, excluding unlinked entries. Text similarity
is not evidence of a shared weakness. Opening an example resolves the note
again under both revisions and replays its exact source path in one
transaction before changing the workspace. It does not alter the saved
branch or source; explicit branch resume returns to the original hypothesis.
No new plugin capability or model-authored action is introduced.
