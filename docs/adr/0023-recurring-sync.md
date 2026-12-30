# 0023 · Recurring account sync (03B.1)

Accepted. A connected account can opt in to one recurring job. Existing
accounts start unscheduled. This slice exposes Rust configuration and one
tick; desktop lifecycle and controls follow in 03B.3.

- ARCHITECTURE: scheduler dispatches an opaque ID to a supplied handler and
  computes a UTC deadline from completion time. Adapters resolve the ID to
  a connected account and reuse the manual provider path. No domain module
  needs an HTTP client, SQLite or a desktop runtime.
- DATABASE: migration 0009 keys sync_jobs by account with a separate stable
  job ID. Configuration checks the library revision. Disconnect removes the
  schedule in the same transaction and retains the cursor. Matching-schema
  restore copies jobs and deadlines. Operational deadlines do not change the
  library revision. An edited interval applies after the next run.
- SECURITY: network permission remains session-only. Offline cancels provider
  work and blocks new requests. A single shared Providers instance admits
  one tick at a time, selecting the earliest due job, then the lowest ID.
  The desktop must cancel and drain before editing accounts, restoring or
  closing. Concurrent desktop processes sharing a profile are unsupported.
- Recovery: leave work due until the handler finishes. Process interruption
  can repeat a batch; ADR 0021 checkpoints and game identity make replay safe.
  Allow intervals of 5–1440 minutes. Continue partial batches after one second,
  honor host deadlines, and retry other failures after one minute, doubling
  up to an hour. Offline and cancellation leave the deadline untouched.
