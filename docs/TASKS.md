# Delivery queue

Each ID depends on the previous ID by default. Acceptance includes AGENTS.md gates. Split large IDs into documented incremental slices before coding. Preserve the parent acceptance criteria.

Finish every completed task or slice with a local Git commit after `just check`, the acceptance demo and the progress update. Follow AGENTS.md for scope and report the commit hash.

## 00A · Linux foundation
Build Linux shell, generated get_app_info IPC and initial just check per BOOTSTRAP. Settings displays real platform/version. Simulated IPC failure is recoverable.

## 00B · Engineering gates
Complete TESTING gates, architecture matrix, Storybook, hooks and private GitHub Actions. Show a prohibited dependency fails and a clean checkout passes.

Verification increments within 00B:
1. Enforce Rust and TypeScript edges, including negative rename and alias fixtures.
2. Exercise Rust properties, browser recovery, Storybook themes and native desktop metadata.
3. Compose local gates, hooks and private CI; verify an isolated clone and report advisory freshness.

## 01A · Local games
Implement chess-core and SQLite migration. Import PGN/FEN and manual games. Preserve raw text. Duplicate, illegal and branched input follow DATABASE.

Planned verification slices (parent acceptance remains unchanged):
1. Establish chess-core with validated FEN, legal SAN/UCI moves, immutable snapshots and undo. Cover special moves, illegal input and SAN/replay properties.
2. Parse bounded PGN with branches, preserve source text and retain valid neighboring games with game/ply diagnostics.
3. Add game-library ports and a SQLite adapter with transactional migrations, immutable imports, offline deduplication and collision handling.
4. Wire generated IPC and localized FEN/PGN/manual import UI; exercise durable imports and recoverable failures through the desktop bridge.

Slice 1 prerequisite resolved: the owner approved shakmaty's GPL-3.0-or-later license. ADR 0004 records the version-specific cargo-deny exception and distribution follow-up.

## 01B · Library workspace
Search, filter, collect, open and export games. Navigate Chessground by mouse and keyboard, branch, flip, undo and restore after restart. Demonstrate backup restore.

Planned verification slices (parent acceptance remains unchanged):

1. List durable games and studies, search normalized player names, filter kind/result and navigate bounded pages through generated IPC and localized UI. Cover retry, stale responses, duplicates and restart.
2. Open source trees on an accessible Chessground board; navigate, flip, undo, branch and restore the cursor after restart without rewriting imports.
3. Persist collections and export selected games with comments and every branch.
4. Create an online SQLite backup and verify a fresh-location restore before replacement, including corrupt/incompatible backup recovery.

## 02A · Stockfish
Supervise UCI, select binary, manage budgets and cached runs. Preempt background jobs. An engine crash preserves the game and shows retry.

Planned verification slices (parent acceptance remains unchanged):

1. Probe a trusted, explicitly selected local Stockfish executable from Rust. Negotiate bounded Threads, Hash and MultiPV, require readiness and clean shutdown, supervise timeouts and crashes with a bounded retry. Exercise real and scripted processes.
2. Search legal roots with history, terminal checks, node limits and candidate constraints. Validate complete MultiPV iterations, scores and lines, stop and drain bestmove; cover stale output, cancellation and real-engine legality.
3. Schedule interactive and background runs with preemption and aggregate resource limits. Migrate versioned evidence storage and verify compatible cache hits and invalidation.
4. Wire trusted native selection, budgets and analysis through generated IPC and localized desktop UI. Demonstrate crash recovery and retry without losing the open game.

## 02B · Move review
Implement ENGINE_ANALYSIS grading, graph, per-side coverage and jump to critical moments. Re-evaluate one node without deleting the prior run. No score for unverified moves.

Planned verification slices (parent acceptance remains unchanged):

1. Negotiate optional Stockfish WDL, retain validated mover-relative counts and exact engine expectation per verified PV, and version cache compatibility. Exercise real and scripted processes, missing support and invalid evidence.
2. Compare best and played moves at the same legal root and budget, searching missing candidates. Verify versioned grading boundaries, uncertainty, forced moves, Black perspective and independent White-oriented chart samples.
3. Persist node/run references and classifier versions, support quick and deeper passes, append-only re-evaluation and per-side coverage. Verify restart, backup and incomplete jobs.
4. Wire generated IPC and localized accessible review, thresholds, graph, critical jumps and node refresh. Exercise keyboard navigation, stale results and recovery on desktop.

## 03A · Online import
Implement per-account adapters and manual refresh for both platforms. Fixture with two accounts on one host and shared game imports once with both perspectives.

Planned verification slices (parent acceptance remains unchanged):

1. Validate one finished PGN per external game through game-library and persist platform identities, immutable sources and account perspectives atomically. Exercise overlapping accounts, collisions, restart and backup restore.
2. Implement bounded Lichess user exports and Chess.com monthly archive adapters. Test finished-only filtering, account isolation, host serialization, overlap, cancellation, offline mode, retries and durable per-account checkpoints against local HTTP fixtures.
3. Connect account management and explicit manual refresh to generated IPC and localized desktop UI. Demonstrate both platforms, shared perspectives, offline behavior and recoverable errors through the desktop bridge.

## 03B · Background sync
Schedule resumable sync and automatic analysis. Offline toggle stops network. Interrupted archive resumes without duplicates or cursor loss.

Planned verification slices (parent acceptance remains unchanged):

1. Persist opt-in recurring account jobs and dispatch one due refresh per tick through the shared providers. Verify deadlines, offline interruption, archive replay, disconnect, migration and restore.
2. Queue automatic quick analysis for newly imported games once per game; resume verified checkpoints with bounded resources and interactive preemption.
3. Wire the desktop timer, cancellation and shutdown, generated IPC and localized schedule, progress and pause controls. Demonstrate both background workflows including offline and restart.

## 04A · Model adapters
Connect LM Studio and OpenAI with separate model selection, secret storage, capability probe and budgets. Broken native calls fall back locally. No implicit paid requests.

Planned verification slices (parent acceptance remains unchanged):

1. Discover LM Studio models and probe a selected or manually entered ID on loopback. Verify bounded, cancellable native → JSON schema → host-led negotiation and hostile responses over local HTTP.
2. Implement bounded local generation with runtime fallback, per-task routing, usage accounting and redacted diagnostics.
3. Add separate OpenAI model selection, secret storage, explicit minimized context approval, cost limits, offline and stop controls. Exercise cloud paths against fixtures only.
4. Wire generated IPC, localized desktop settings and provider tests, including independent selections, consent and recovery.

## 04B · Interactive agent
Implement typed plugin registry and Rust loop. Ask for last rapid loss, open it, annotate a verified line, play and restore. Reject stale events. Render tool activity and cancellation.

Planned verification slices (parent acceptance remains unchanged):

1. Register typed build-time tools and dispatch a read-only `board.snapshot` against the real workspace. Verify permissions, session and revision guards, source identity, malformed data, timeout and cancellation.
2. Search last rapid loss by account perspective and timestamp and open the exact source node through authorized tools. Cover ambiguous scope, incomplete metadata and stale writes.
3. Resolve verified engine lines, annotate, play a temporary preview and restore. Reject mismatched evidence and obsolete events.
4. Implement the bounded Rust turn loop, model integration, validation, deterministic fallback, activity and cancellation.
5. Connect generated IPC and localized desktop conversation, activity and board playback. Demonstrate the complete request, recovery and restoration.

## 05A · Knowledge
Compute before/after feature sets and verified tactical witnesses from CHESS_KNOWLEDGE. Test pinned defenders and special moves. Geometric attack alone never implies material gain.

Planned verification slices (parent acceptance remains unchanged):

1. Replay a move from a legal path and diff versioned facts for occupancy, material counts, attacks, geometric defenders, legal captures and mobility. Exercise Nf3, pins, discovered lines, special moves and invalid or terminal roots.
2. Extend the same keys with files, pawn structure, weak squares, cover, center and space. Label strategic interpretations and test mirrored positions.
3. Extract candidate motifs and verify searched reply lines through analysis. Compare played and engine alternatives, rank changes and withhold unsupported gains, including an apparent fork refuted by check.

## 05B · Position Diff
Render localized comparison cards with evidence highlights and optional second board. Explain played vs best continuation. Unsupported statements trigger fallback. Restore main cursor.

Planned verification slices (parent acceptance remains unchanged):

1. Resolve a selected source review checkpoint to a read-only Position Diff in adapters. Replay the exact history and engine evidence after restart, preserve a separate hypothesis cursor and reject obsolete or corrupt references.
2. Expose generated desktop IPC and localized played and engine cards with linked facts, grades, continuation and evidence-only fallback. Exercise unsupported statements, stale responses and recovery.
3. Highlight evidence on hover, focus and pin, add an optional isolated comparison board and verify dismissal, navigation and cursor restoration on desktop.

## 06A · Persistent coach
Implement four memory scopes, session branches, FTS5, persona editor and reset. Restore selected game, move and conversation. Forget a derived claim with dependent summaries.

Planned verification slices (parent acceptance remains unchanged):

1. Persist scoped notes, player statements, derived claims and dependent summaries. Verify source identity, literal FTS5 search, edits, transitive forgetting, restart and backup restore through the Rust facade.
2. Persist branching coach sessions and messages with exact board checkpoints. Verify atomic resume, branch isolation and stale revisions.
3. Expose memory inspection, editing, export, forgetting and persona editing/reset through generated IPC and localized controls. Verify capability isolation.
4. Connect desktop conversations and session branches, demonstrate offline restart at the selected game and move, and exercise recovery and dependent forgetting in the UI.

## 06B · MVP lesson
Deliver full PRODUCT lesson in Russian. Wait for a move, allow another sound line, explain, save takeaway and resume offline. Run the entire quality suite and record a Linux walkthrough.

Planned verification slices (parent acceptance remains unchanged):

1. Open a reviewed decision without hints and assess legal attempts through the Rust facade. Accept sound alternatives, withhold unsupported verdicts and reject obsolete evidence without moving the workspace.
2. Persist lesson waits, progressive hints and verified attempts by session branch. Verify idempotent submission, cancellation, restart, backup and restoration of the original cursor.
3. Connect the coach and generated IPC to localized guided review. Ask in Russian, hide solutions, wait for board input, explain and replay the compared replies, then exit to the original game.
4. Save a linked takeaway, resume offline and revisit previous examples at the supporting ply. Verify the complete PRODUCT lesson on Linux and record the release walkthrough.

## UX.2 · Workspace layout from principles (follow-up)
Implement the layout in DESIGN_SYSTEM and ADR 0043: left navigation as
implemented, board with evaluation strip in the center, right rail split
between the clickable move list and the coach, analysis details on request
in the right rail, local per-panel states instead of a global pending lock,
coach preview as a board overlay, and a default starting-position board
with a session-local temporary line saved only on request. Import and
accounts stay expanded under the board; all move inputs are retained.
Preserve evidence, legality, and generated IPC boundaries. Add positive and
failure fixtures for each changed principle. Split into verification slices
before coding.

Planned verification slices (parent acceptance remains unchanged):

1. Replace the path dropdown and detached branch controls with one accessible
   clickable move list from the acknowledged workspace path and immediate
   continuations. Highlight the current ply and label hypotheses by text and
   shape. Preserve UCI, board input and Arrow/Home navigation; verify failed
   selection and narrow-screen restoration. No full-tree IPC change.
2. Arrange the opened workspace into the center board column and 360 px right
   rail, with moves above coach, analysis on request, and the evidence-backed
   evaluation strip under the board. Preserve context across functional modes,
   persist split sizes and verify stacked ordering below 720 px.
3. Separate panel request states and generations so coach, analysis, library
   and account work cannot globally lock board input. Exercise simultaneous
   operations, conflicts, cancellation and obsolete replies.
4. Make coach playback an isolated overlay on the playable main board; retain
   UCI input and verify Escape focus return, navigation and stale preview
   rejection without rewriting workspace state.
5. Add the default starting board with Rust-owned session-local legal moves,
   explicit Save as game, discarded unsaved lines on restart and persisted
   default/source selection. Add generated IPC and an ADR for state ownership;
   verify no library writes before saving and no unsupported evaluation.

Verification increments within UX.2.5 (parent acceptance remains unchanged):

1. **UX.2.5.1**: implement the Rust-owned, bounded session-local starting
   board with legal branching, navigation and orientation. Explicitly save
   the complete tree through the library facade with board/library revision
   guards. Verify no pre-save writes, restart discard, atomic failure, retry,
   immutable source isolation and no invented evidence. Record state ownership
   in an ADR. No desktop selection, migration or UI in this increment.
2. **UX.2.5.2**: integrate the temporary board into the desktop workspace,
   persist default/source selection with a migration and compatible restore,
   generate IPC and add localized default-board and Save as game controls.
   Verify input methods, stale replies, explicit save/open, restart discard
   and restored selection through the real Linux bridge.

## UX.3 · Owner-led usability assessment

Depends on UX.2.5. Run before 07: the owner still finds the interface
uncomfortable after the implemented UX changes. Passing layout specifications
and automated tests is not evidence that the workspace is easy to use.

Assess the running application with the owner on their actual window size
and input method. Observe opening/importing a game, making and exploring moves,
requesting and dismissing a coach line, finding analysis, completing a lesson,
and returning to the previous context. Include loading, failure/retry and
restart paths. Do not silently substitute an expert walkthrough for owner
observation or access real accounts without permission.

Record a reproducible usability report with environment, task goals, observed
hesitations, extra actions, scrolling, discoverability, confusing labels,
context loss and accessibility problems. Separate owner reports, directly
observed behaviour and untested hypotheses. Rank findings by impact and
frequency, not visual preference alone; link screenshots or steps where useful.
Include a successful scenario and a failed or confusing scenario.

Acceptance: review the findings with the owner and agree a short prioritized
remediation queue, with observable before/after criteria and verification
scenarios for each selected fix. Record unresolved disagreements and missing
observations explicitly. The assessment does not authorize a speculative
redesign or mark usability problems fixed; implement agreed fixes in separate
scoped tasks. If owner observation is unavailable, record that blocker and
leave this ID open rather than declaring success from screenshots or tests.

### UX.3.1 · Board continuity and notation

Owner-requested first fix: keep the board mounted across moves, follow the
supplied board reference, draw verified engine and coach arrows, and keep
alternate continuations visible. See ADR 0052 for scope, limits and checks.
This does not close the remaining owner observation work in UX.3.

### UX.3.5 · Stockfish configuration

The owner requested moving engine configuration to Settings. Make native
selection available before opening a game, retain the selection and valid
limits across tabs for the session, and keep analysis controls in the rail.
Check cancellation, invalid limits and saved-source restrictions (ADR 0053).

## 07 · Personal practice
Generate drills from verified personal mistakes. Add defense, conversion and opening drills, play-out against engine and FSRS scheduling. Persist due dates and prevent duplicate attempts.

## 08A · Human choices
Configure Maia runtime, rating buckets and resource limits. Label probabilities separately. Missing weights leave Stockfish available.

## 08B · Performance
Implement cohort pipeline and held-out report per ENGINE_ANALYSIS. Publish intervals only when supported. Show independent account histories, phases and uncertainty.

## 09 · Proactive coach
Ship repertoire tree, plan, dashboard, weekly review, opt-in schedules and resource controls. Evidence links reopen exact games. Dismissed suggestions stay dismissed.

## 10 · Android companion
Pair to desktop, cache selected lessons, practice offline and reconcile once. Verify revocation and concurrent note conflicts. No required cloud account.

## 11 · Voice
Optional local STT/TTS, push-to-talk, cancellation and synchronized board playback. Text lesson works with audio disabled.
