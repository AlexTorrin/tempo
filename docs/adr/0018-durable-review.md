# 0018 · Durable source review (02B.3)

DATABASE: append one checkpoint per completed source mainline edge, with
classifier, node budget and exact run references. A full restore replaces
checkpoints together with their evidence and advances a local generation
to invalidate in-flight writes. Backups still require matching migrations.

ARCHITECTURE and CHESS_KNOWLEDGE: adapters load branch zero of one record,
replaying each UCI and checking the child FEN through chess-core. Analysis
receives snapshots only. No comments, side variations or hypotheses enter
played-game coverage. A ply belongs to its actual pre-move side.

SECURITY and ENGINE_ANALYSIS: run sequentially through the pinned queue.
Stop at the first failed ply; completed checkpoints survive cancellation.
Quick resumes missing, incompatible or lower-budget plies. Deep increases the budget for
loss above 500 bp, uncertainty or explicit bookmarks. Interactive refresh
bypasses the cache for one edge. Latest completed review per classifier
wins. Reconstruct the grade from checksummed, compatible exact runs on
read; missing WDL and uncertainty do not count as verified. Report verified
plies over all played plies per side, including forced moves; no accuracy.
