# 0026 · Probe one local model at a time

The `llm` facade owns model ID validation and the three-step negotiation policy.
`adapters::LmStudio` owns HTTP and response validation. The caller supplies a
numeric loopback socket and either selects an ID from `GET /v1/models` or enters
one manually. An empty list is valid. The selected ID stays in the JSON body.
One shared instance rejects concurrent operations. Disable proxies, redirects
and retries; trust the operator to select a local service that does not relay
requests. Loopback does not authenticate the process.

Each explicit probe sends only fixed synthetic prompts to `/v1/chat/completions`.
No database, memory, credentials, board data or registered tools participate.
The synthetic function is never executed. Test an exact call, then a constrained
JSON acknowledgement, then plain text. Unsupported fields (400/422) or a
nonmatching completion permit downgrade on the same socket and ID. Other
HTTP failures, invalid envelopes, oversized bodies, cancellation and timeout
stop the operation. Limit each completion to 64 requested output tokens, each
response to 256 KiB and the entire operation to 45 seconds. Provider token
counts are descriptive; missing usage stays unknown.

Only a matching acknowledgement selects a mode. It predicts format support
for this request and confers no permissions or chess evidence. No persistence
or migration is required. Later generation must validate each response again.
