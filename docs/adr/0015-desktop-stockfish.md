# 0015 · Desktop Stockfish selection and analysis (02A.4)

SECURITY: only the main window can request the Linux GTK prompt. Enter an
absolute path and explicitly trust an executable with embedded weights. The
webview cannot provide a path or UCI text. Selection pins the canonical file
digest in memory. Each job checks it before cache lookup or launch. UCI
negotiation occurs on the first uncached search. No sandbox, authentication,
external weight detection or protection against concurrent file replacement:
use a trusted installation directory. No executable is bundled.

ARCHITECTURE and PLUGIN_SDK: the desktop owns a single selected queue.
Selection and search are exclusive; restore waits for completion. Bind the
selection to the session and selection request ID. Cancellation targets a
specific active request in that session. Match response IDs and board
revision. No plugin capabilities added. Leaving the board drops the UI
selection and requests cancellation; a completed insert can survive that race.

DATABASE and CHESS_KNOWLEDGE: read the root FEN and source/hypothesis path
in the existing workspace transaction. Replay SAN via chess-core, require
the current FEN, and recheck revision after analysis. Use migration 0004
unchanged. No analysis write to imported trees or board state.

ENGINE_ANALYSIS and DESIGN_SYSTEM: expose node target, Threads, Hash and
MultiPV within engine bounds. Display only complete replayable lines with
run ID, cache status, depth, nodes and root-side score, keeping signed mate
distance separate. No grade or tactical inference. Clear results on revision
or budget change. A failed search leaves the position and limits available
for explicit retry.
