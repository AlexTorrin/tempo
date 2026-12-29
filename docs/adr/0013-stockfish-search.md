# 0013 · One bounded Stockfish search per process (02A.2)

The caller supplies a trusted path, settings, a `chess-core` GameLine, node
budget and optional root candidates to `engine::search`. Only `engine` owns
the supervised process (ARCHITECTURE). Reuse ADR 0012 selection and handshake.
Compose UCI from canonical root FEN, legal path and distinct legal candidate
tokens only (SECURITY). Reject checkmate, stalemate, insufficient material,
fivefold repetition and 150 halfmoves at the current node before launch.
Claimable draws remain playable; no history is inferred before a study FEN.

Send `go nodes` (1 through 100 million per attempt), with `searchmoves` last.
Stockfish can overshoot the node target. Allow five seconds each for startup
and shutdown, 60 for search, 8192 search lines of at most 8192 bytes and
256 plies per PV. On cancellation or search timeout send `stop`, allow one
second to drain through `bestmove` and quit, then kill and reap if needed.
Await the search after signalling cancellation. Retry exit or timeout once
from scratch. A fresh process avoids cross-job stale replies at startup cost.

ENGINE_ANALYSIS: retain the latest contiguous exact MultiPV batch starting
at rank one with distinct roots and one depth, capped by available choices.
Stockfish can finish with mixed depths or bounds. Never combine batches.
Require matching `bestmove`, clean EOF and successful exit. Malformed lines,
illegal moves or absent evidence fail closed. Replay every PV and ponder
through chess-core (CHESS_KNOWLEDGE); no material conclusions or grades.
Keep signed mate moves separate from centipawns, both from the root mover.
Preserve completed depth and node count with engine identity and settings.
DATABASE requires additional history, constraints, budget, network and
version identity for durable runs. No cache or persistence in this slice.
