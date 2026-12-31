# UX.3.5 · Stockfish configuration in Settings

The owner requested moving Stockfish configuration out of the analysis
rail. This amends ADR 0015's UI selection lifetime.

- The desktop `features/stockfish` session lives above Games and Settings.
  Settings owns the native selection action and four numeric inputs. The
  React session retains the opaque selection ID and limits across tab and
  position changes until application exit. No file path or trust decision
  is persisted. Cancelled replacement keeps the last successful selection.
- ARCHITECTURE and SECURITY: use the existing generated IPC. The host checks
  the workspace revision before the native prompt, including on the default
  board. Program selection does not read a saved line as a prerequisite.
  Rust still owns the file digest, installed queue and session checks.
- DESIGN_SYSTEM and ENGINE_ANALYSIS: the rail links to Settings until a
  selection and valid limits are available. It keeps analysis, cancellation,
  review and evidence controls. Leaving the workspace still cancels active
  analysis and discards its transient display. Reopening a saved report is
  explicit. Position search and review still require an opened saved source.
  The limits do not reconfigure coach or background jobs.
- PLUGIN_SDK: this grants no new tools or model capabilities. Evidence is
  still bound to the acknowledged position; manual limits cannot create a
  recommendation or evaluation.
