# 0039 · Accepted · Saved comparisons in the desktop review

- ARCHITECTURE and SECURITY: reuse the main-window `stockfish` command.
  `Compare` accepts a source node and checkpoint as strings. Resolve the
  record from the revision-checked workspace before engine selection.
  No new capability, process, network request or model output is involved.
- DATABASE and PLUGIN_SDK: use the read transaction in ADR 0038. Keep
  migration 0005. Scope each observation to this report and checkpoint;
  its opaque ID includes extractor, source parent, UCI, side and feature
  with chess notation. Discard mismatched replies and unmount on close,
  changed selection, revision or replacement report.
- CHESS_KNOWLEDGE and ENGINE_ANALYSIS: project the replayed assessment,
  ranked changes, run and one-based PV. Preserve nullable observations
  (including turn-only mobility). Only a searched line with a reply can
  supply material change, and only at that line's endpoint. There is no
  free-form claim channel. A missing alternative means the top move was
  played. A missing witness leaves the board facts available.
- DESIGN_SYSTEM: use localized labels for geometry, legal moves, candidate
  motifs and strategic interpretations. Keep grades readable without color.
  Display three changes by default and use keyboard-accessible disclosure
  for the rest. No comparison action navigates the main board.
