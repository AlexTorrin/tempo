# 0021 · Manual provider refresh (03A.2)

Accepted. The desktop must share one `Providers` instance, cancel and drain
refreshes before restoring a backup or closing the profile, and explicitly
enable networking. Scheduling and account configuration remain separate.

- ARCHITECTURE: `adapters` owns HTTP and SQLite. A refresh takes a platform
  and validated username. Only the provider supplies the game ID, completion
  metadata and PGN. `game-library` validates the participant, result and legal
  replay before `OnlineStore` commits each game under ADR 0020. Chess.com IDs
  include `live-` or `daily-` to separate number spaces.
- SECURITY: public HTTPS GETs only, fixed origins, no redirects, proxies or
  credentials. The test build can substitute a loopback listener. Rebuild
  archive paths from validated year/month values. Limit each response to
  16 MiB and 30 seconds. Offline cancels the current network generation,
  including queued requests and retry delays. An individual cancellation
  leaves other accounts enabled. An in-progress SQLite write may finish.
- DATABASE: serialize a refresh per host. Commit a cursor only after all
  eligible games on that page or month are durable. Repeat partial work by
  external ID. Cursor changes advance the library revision; matching-schema
  restore replaces cursors with their sources and retains the later host
  deadline. Retry transport and 5xx failures twice (500 and 1500 ms delays).
  Return a durable UTC retry deadline for Retry-After or 429 (at least one
  minute on 429), shared by accounts on that host.

Use the [Lichess export](https://lichess.org/api#tag/Games/operation/apiGamesUser)
as ascending NDJSON with PGN, ten pages of 200 per invocation. Resume a full
page at its inclusive creation millisecond. Stop on a saturated timestamp.
After a short page, overlap one day on the next refresh. Late finishes in
older correspondence games can escape that window. Chess.com uses the public
archive index (up to 1200 entries), up to 24 listed months per invocation
and 10,000 rows per month. Revisit the latest checkpoint month for updates.
Older archive corrections require a rescan. `more` requests another invocation;
processed counts include repeated games. Invalid data fails the page. Only
standard games are supported. Live service compatibility is unverified.
