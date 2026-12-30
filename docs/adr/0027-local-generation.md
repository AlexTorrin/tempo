# 0027 · Local drafts and usage

The caller selects an explanation or summary and supplies only the context
for that task. `llm` resolves an explicit in-memory local route (model,
starting mode from negotiation, output allowance). Missing routes fail closed.
`adapters::LmStudio` sends the original context to that same loopback model
on every attempt under one shared slot and 45-second deadline (ADR 0026).
No cloud, history lookup, memory write or database migration participates.

Limit input to 16 KiB UTF-8 and reserve 1–1024 requested completion tokens
per attempt, at most 3072 across three formats. This bounds requests; actual
tokenization and context capacity depend on the operator's model. Cap each
response at 256 KiB and each draft at 8 KiB. Try each remaining format once:
native `tempo_draft`, one schema repair, then host-led plain text. Downgrade
only on a format mismatch or unsupported fields (400/422). Stop on refusal,
truncation, invalid envelopes, other HTTP errors, cancellation or timeout.
Never feed a rejected reply into another request.

The only structured result is one text field. All drafts are untrusted data,
with no tool dispatch, evidence, UI or persistence authority. Semantic checks
belong to the consuming agent. Diagnostics contain task, elapsed time, modes,
reported usage and typed outcome only. Count interrupted attempts; missing
or overflowing totals stay unknown. Local calls incur no API charge. Never
log IDs, context, arguments, reasoning, responses or transport error strings.
