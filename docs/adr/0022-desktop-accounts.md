# 0022 · Desktop manual refresh (03A.3)

Accepted. The Games page manages public usernames without credentials or proof
of ownership. Manual refresh is a foreground library operation. Scheduling
belongs to 03B.

- ARCHITECTURE and PLUGIN_SDK: extend the existing main-window `local_library`
  request with one generated `Accounts` action. Reject mixed mutations. Check
  request and session correlation, ignore superseded replies, and require the
  current library revision before enabling, configuring or starting a refresh.
  The emergency offline action also works after partial commits advance the
  revision. No agent tool, endpoint, path or executable content crosses IPC.
- SECURITY: start offline. Enabling the shared Rust client grants session
  permission only. Refresh must name an exact connected row. Only ADR 0021's
  bounded provider code can issue requests. The test dependency enables a
  loopback constructor restricted to 127.0.0.1. No IPC selects the origin.
  Admit one manual operation at a time. Offline cancels and drains; restore
  holds the same gate through replacement. Normal app exit drains too.
- DATABASE: migration 0008 connects prior account rows. Add and disconnect
  share the library revision and SQLite write lock. Disconnect retains the
  original spelling, perspective links, immutable sources and cursor for
  reconnect. Matching-schema backup already copies the entire accounts table.
  Account color counts come from account_games; library totals count games.
- DESIGN_SYSTEM: use localized keyboard controls, named per-account actions,
  explicit offline, busy and partial states, retry deadlines and counts that
  include overlap. Refresh returns to page one with current filters. Re-read
  durable rows even after provider errors or cancellation.
