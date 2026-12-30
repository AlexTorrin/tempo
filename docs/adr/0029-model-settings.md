# 0029 · Desktop model settings

The main window alone receives `model_settings`. React uses generated IPC.
The desktop owns one in-memory settings service alongside the shared network
controls. Model selections survive navigation until exit. No database or
backup format changes: credentials stay in session memory or Secret Service,
and neither consent nor allowances are restored from a backup.

- Architecture: serialize changes against a settings revision. Match session
  and request on reply. Reading settings discards an outstanding preview and
  advances the revision. Stop can interrupt work regardless of revision.
- Runtime: each task can select its own loopback address, ID, output limit and
  confirmed mode. Only successful LM Studio probes install a route. Discovery
  and probing are explicit. Neither can initiate a cloud call.
- Security: funding requires an explicit new session with a cap in cents and
  upper rates in nanodollars per token. Stop before replacing the session.
  Loading a stored key requires submitting the funding form with an empty
  password. Saving is opt-in. If unavailable, retry with a session key.
  Background permission starts disabled and schedules no work.
- Consent: show the exact ADR 0028 payload for the chess-core starting
  position and maximum reservation. Only a separate approval from the same
  window session and revision can consume that preview. Offline and restore
  revoke previews and interrupt pending tests. Cancellation cannot recall
  a sent request or refund a reservation. The Games network switch also
  controls OpenAI; enabling it can resume existing account schedules.
- UI and extension safety: render IDs and request bodies as text. Never send
  model prose, provider errors or stored keys to the view. Report elapsed
  time, attempts, optional usage and cost on completed tests. Localize errors,
  support retry and ignore late replies after stop.

Use a concrete future type for the negotiation callback so the Tauri command
future is Send. The test-only loopback override replaces the credential with
a fixed dummy before switching endpoints. Production has no cloud URL input.
