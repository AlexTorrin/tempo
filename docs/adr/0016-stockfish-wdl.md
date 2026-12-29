# 0016 · Stockfish expectation evidence (02B.1)

ARCHITECTURE and SECURITY: a board search still goes through the desktop's
pinned queue. Only `engine` negotiates UCI. Enable `UCI_ShowWDL` before
`isready` when advertised as a check option. A build without this option
can still supply scores and lines; its expectation is unavailable.

ENGINE_ANALYSIS: keep each PV's win, draw and loss counts in root mover
order. Require three unsigned counts totalling 1000 and consistent option
presence across the returned batch. Compute engine expectation in basis
points as `10 * wins + 5 * draws`, preserving half draws exactly. Never
derive WDL from centipawns or mate. A bound before or after WDL invalidates
the entire batch. CHESS_KNOWLEDGE: replay every line through chess-core;
expectation alone establishes no tactic or material gain.

DATABASE: retain ADR 0014's append-only JSON storage. `stockfish-exact-v2`
identifies the new option policy, probe flag and per-PV counts. Old keys
remain stored and miss on lookup. Validate totals on decode and check
presence against the probe on cache hits. No schema or IPC change.
Comparison, grades and chart orientation belong to analysis in 02B.2.
