# 0028 · Explicit OpenAI sessions

`llm` owns route and pricing validation. `adapters::OpenAi` owns transport,
one key, one spending allowance and the consent state. The desktop must
share one session, start offline, forward network changes, and require
explicit funding on creation or replacement. Stop the old session before
replacing it or forgetting its key. Local routes never invoke this adapter.

Choose a Chat Completions model per task. The host supplies a chess-core
position snapshot. Only its canonical FEN accompanies the fixed instruction
for a Russian explanation or summary. A position can still identify a game.
Show the exact JSON, purpose and maximum charge before consuming the opaque
preview once. Keep the preview in Rust and invalidate it on desktop selection
changes. All policy changes cancel requests and revoke previews. Background
work additionally requires separate consent. No scheduling or automatic
paid probe is introduced. Test a cloud model with the same approval path.

Use the fixed HTTPS endpoint with store disabled, no proxy, redirects or
retries, one in-flight request, a 45-second deadline and the shared 256 KiB
response limit. Plain text drafts have no tool, evidence or memory authority.
No imported annotations, account identifiers, saved dialogue or secrets
enter the request body. Provider retention policies still apply.

The hard session cap is in integer USD nanodollars. Configure trusted upper
rates and the full context window for the selected text model. Missing,
zero or overflowing pricing blocks calls. Reserve the entire input window
plus the requested output limit before sending. Never release reservations:
timeouts, cancellation and dishonest usage cannot replenish the allowance.
Report a separate estimate from consistent provider counts. This conservative
policy can exhaust the allowance early. Incorrect rates, window sizes or
additional charges can invalidate the estimate; it cannot enforce an account
billing limit. Reconfirm rates and cap for each new session.

Use Linux Secret Service via `/usr/bin/secret-tool` with fixed attributes,
standard input for storage and a 30-second timeout. Session keys remain
usable in memory if persistence is unavailable. Never serialize, log or
back up the key. No SQLite migration or durable consent. Memory erasure
and isolation from other processes with access to the keyring are outside
this guarantee.
