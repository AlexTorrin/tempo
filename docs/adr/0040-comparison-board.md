# 0040 · Accepted · Isolated evidence board

The workspace cursor can point to a hypothesis unrelated to the reviewed
move. Drawing a reviewed fact there would attach it to the wrong position.

- CHESS_KNOWLEDGE: desktop projects both FENs from each replayed
  `MoveFacts` into the existing generated `Compare` response. Project
  squares from the typed key, including a distinct en passant victim and
  all eight squares of a file. Counts without locations have no circles.
- ENGINE_ANALYSIS: the played and alternative cards retain their own
  run and PV. Circles indicate observations. They provide no recommendation
  or material conclusion. No new search, write or schema change is needed.
- PLUGIN_SDK: scope selection to the accepted card instance. A disappearing
  observation uses the pre-move snapshot; otherwise use that card's
  result. Discard local state with the comparison on revision or report
  replacement. No overlay command or permission is needed.
- DESIGN_SYSTEM: the Games page owns focus, hover and pin state and
  announces squares even with the board hidden. Only an explicit request
  mounts the view-only Chessground instance. Its frame and orientation
  are local. Dismissal leaves the workspace cursor and orientation intact.
