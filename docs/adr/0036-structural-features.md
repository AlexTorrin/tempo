# 0036 · Accepted · Structural features in board-v2

The move comparison from ADR 0035 now computes `Key::Structure` for
both sides from each replayed `chess-core` placement list. Keys retain
absolute algebraic coordinates. Relative ranks count from the affected
side's home rank. The expanded result uses `board-v2` throughout.

CHESS_KNOWLEDGE requires labeled interpretations. `Key::confidence()`
classifies snapshot entries and drives the diff. Geometric facts use
the following conventions:

- An open file contains no pawns and appears for both sides. A semi-open
  file contains only opposing pawns from the observer's perspective.
  Islands count runs of adjacent files with friendly pawns, including
  an explicit count of zero for a pawnless side.
- Mark every pawn sharing a file with another friendly pawn as doubled.
  An isolated pawn has no friendly pawn on either adjacent file. A passed
  pawn has no enemy pawn ahead on its own or adjacent files. This test
  ignores friendly blockers, so doubled pawns can both qualify.
- King cover links the king to each friendly pawn one rank ahead within
  one file. Center control counts geometric attackers per side on d4,
  e4, d5 and e5, including zero, pinned attacks and defended occupants.

The following strategic interpretations are deliberately limited:

- A backward pawn has friendly neighbors on adjacent files, all farther
  advanced. Its next square is empty and attacked by an opposing pawn.
- A weak square is on relative rank three or four, attacked by the
  opponent and beyond current or potential pawn support. Any friendly
  pawn behind it on an adjacent file counts as potential support, even
  with blockers. Future captures changing files are outside this model.
- Space marks each square in the opposing half attacked by a friendly
  pawn and unchallenged by enemy pawns. Other pieces may contest it.

ENGINE_ANALYSIS requires verified evidence for judgments about the move.
These changes carry no evaluation, gain, grade or recommendation.
Terminal replay guards remain in `compare`. No storage or IPC changes.
