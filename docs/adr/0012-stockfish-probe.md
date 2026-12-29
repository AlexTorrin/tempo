# 0012 · Stockfish startup supervision (02A.1)

The `engine` facade owns the UCI child and its lifetime (ARCHITECTURE).
The operator supplies a trusted local executable to the `probe` example.
Rust resolves an absolute regular file and spawns it directly, with no shell
or arguments (SECURITY). The OS checks execution permission. Neither a path
check nor the engine's self-reported name authenticates code. Only use a
trusted installation. No bundled binary, IPC permission or persisted path.

The child's UCI declarations determine compatibility (ENGINE_ANALYSIS).
Require the Stockfish name and spin ranges for Threads, Hash and MultiPV.
Reject unsupported settings to keep resource use predictable. Initial local
ceilings per probe are 16 threads, 512 MiB hash and 8 lines; defaults are
1, 16 and 1. Send only these options. Require `uciok`, then `readyok`
after configuration, then clean exit on `quit`. Cap startup output at 512
lines of 8192 bytes each. Allow five seconds per exchange including shutdown.
Kill and reap a failed child before restarting. Retry once on timeout or
exit. Dropping the future requests termination via Tokio. Supervision covers
the direct child; this provides no sandbox for untrusted programs.

The result reports identity, requested settings and attempts. A handshake
cannot establish a legal witness (CHESS_KNOWLEDGE) or a versioned analysis
run (DATABASE). There is no score, move recommendation, database access or
schema change. Search and cache compatibility need separate verification.
