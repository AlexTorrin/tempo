# 0042 · Accepted · Branching dialogue checkpoints

- Memory owns the session port. The desktop will list branches by last use
  and pass the observed library and workspace revisions to `Library`.
  These counters guard every write including retries and backup replacement.
  An unrelated library write can require a refresh. Branch revision is the
  number of exchanges, independent of the last-use counter.
- Database: each immutable player/coach exchange links to its predecessor
  and the workspace occurrence, orientation, FEN and revision at save time.
  Forking shares an existing prefix. Only the chosen head advances.
  A branch holds up to 256 exchanges; start another session at the limit.
  This bounds traversal and permits returning the complete transcript.
- Architecture and agent runtime: resume reacquires the record and typed
  node, replays its path through game-library and compares the stored FEN.
  Commit the fresh workspace revision and branch selection together.
  Temporary previews, grants, annotations and pending tool calls stay out
  of dialogue. Lesson exercise state belongs to the later lesson workflow.
- Security: accept only bounded display text as data. The host must exclude
  secrets and private reasoning. No tool or evaluation follows from a message.
  Local backups include the unencrypted transcript.
