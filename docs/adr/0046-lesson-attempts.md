# 0046 · Assess a lesson attempt at a reviewed decision

Accepted for 06B.1.

The host selects a source review checkpoint. The adapter resolves the
workspace revision, record, mainline edge and latest checkpoint in SQLite,
replays the legal history and checks the stored runs as for Position Diff.
Only the pre-move position is exposed while waiting. The lesson has its own
cursor; neither the imported game nor a workspace hypothesis is edited.
Comments and model output cannot supply a line, engine parameters or grade.

On submission chess-core validates UCI. Analysis compares the attempt at
the saved budget and settings on the pinned engine. Require the same root
run and recheck the checkpoint and restore generation after asynchronous
work. Keep the source and trial explanations separate. A one-ply line
provides no reply witness. Under tempo-wdl-v1 accept Best, Excellent and
Good (at most five percentage points lost); withhold a verdict for missing
or uncertain evidence. This uses the existing deep-review cutoff.

This Rust operation may cache searches but records no attempt. The host
must bind the wait to its session and revalidate on durable commit in
06B.2 before exposing lesson.await_move. No new plugin permission or IPC.
