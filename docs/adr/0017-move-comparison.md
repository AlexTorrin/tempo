# 0017 · Move comparison (02B.2)

ARCHITECTURE and CHESS_KNOWLEDGE: `analysis` receives a replayed line and
the played UCI move. Validate on a chess-core copy before submitting work.
One legal choice sets the forced flag; it is excluded from accuracy. No
tactical claims or other tags follow from a score.

SECURITY and DATABASE: require a pinned engine queue. Submit at most three
sequential tickets with the same priority, cancellation, settings, node
target and refresh policy. Keep the verified runs and played PV index for
later node linkage. No repository access, new storage or IPC here.

ENGINE_ANALYSIS: `tempo-wdl-v1` compares root mover expectations only.
Use the unrestricted first PV and the played PV or a single-candidate
search at that same root. Require WDL even for Best. Treat a reversed gap
above the Excellent tolerance (200 basis points) as uncertain; clamp smaller
reversals to zero. Use inclusive loss ceilings 200/500/1000/2000 bp.
For the chart take the unrestricted first PV before and after the move,
reversing Black scores and expectations. A terminal child has no engine
sample. Failed searches return an error without publishing a review.
