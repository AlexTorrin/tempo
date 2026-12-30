# 0025 · Desktop background work (03B.3)

Accepted. Two independent desktop loops sleep two seconds between attempts.
Each uses the open profile and dispatches at most one adapter tick. No extra
process, network origin, schema or Tauri permission is needed.

- ARCHITECTURE and PLUGIN_SDK: extend the correlated library command with
  typed actions and status. Check revisions before starting work or editing
  schedules. Stop remains available after imports advance the revision.
  Ignore obsolete reads and keep the board and form state isolated.
- DATABASE: show persisted account intervals, perspective counts and pending
  quick games (including retries). Reuse migrations 0009 and 0010. Cancel and
  drain scheduled refresh before account edits. Restore stops both workers.
- SECURITY: start offline and paused. Network permission also enables saved
  schedules. Only the session selecting a trusted engine can start automatic
  review. Pause, replacement and exit cancel and drain local jobs. Offline
  stops both manual and scheduled HTTP without affecting local analysis.
- ENGINE_ANALYSIS: clone the pinned queue handle so interactive requests can
  preempt. Use one thread, 16 MiB, one line and a user-selected node target.
- DESIGN_SYSTEM: localized keyboard controls show queue size, activity and
  errors. A failed status read retains the last snapshot and allows retry.
