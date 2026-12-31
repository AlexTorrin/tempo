# Quality gates

## UX.3.1 · Board continuity and variations

Run `cargo test --locked -p adapters --test workspace -p game-library --test temporary`,
`pnpm exec vitest run apps/desktop/tests/{board,default-board}.test.tsx`,
`pnpm build` and `pnpm exec playwright test board.spec.ts` after sourcing
`.local/env`. The default-board browser fixture retains a reference to the
original `cg-board` through e4, Home, rejected e2e5 and c4. Chessground
reuses hidden highlight squares, so count visible squares only.

Manual comparison: import `1. e4 e5 2. Nf3 Nc6 (2... Nf6) *`, select Nc6
and run five Stockfish variations. Compare inside coordinates, b8/c6
highlights and arrow endpoints against the returned lines. Switch between
Nc6 and Nf6 without returning to Nf3; both replies should stay available.
Check the board stays in place during each successful selection. Request a
verified coach line on a supported position, then dismiss with Escape.
Verify both orientations and repeat with a short window. Record owner
feedback separately from the automated and developer checks.

## UX.2.5.2 · Desktop default board and explicit save

Owning modules: desktop `pages/games` and generated board/library IPC;
`game-library` owns legal temporary trees and `adapters` owns session staging,
metadata and transactional saves. ADR 0051 traces each input to this authority
and records the DESIGN_SYSTEM, DATABASE, ARCHITECTURE, PLUGIN_SDK and SECURITY
invariants. Keep the existing light/dark semantic tokens, typography and square
board layout; no new palette, navigation mode or decorative panel is introduced.
Save as game is secondary to moving and appears directly beneath the position,
before keyboard help and the moves/coach rail in stacked layout.

Run after `source .local/env`:

```sh
CARGO_NET_OFFLINE=true just bindings
CARGO_NET_OFFLINE=true cargo test --locked -p adapters --test default_board
CARGO_NET_OFFLINE=true cargo test --locked -p desktop default_board_ipc
pnpm exec vitest run apps/desktop/tests/default-board.test.tsx apps/desktop/tests/board.test.tsx
pnpm build
pnpm exec playwright test apps/desktop/tests/default-board.spec.ts
CARGO_NET_OFFLINE=true just check
```

The five adapter fixtures verify starting legal destinations and zero pre-save
content rows; metadata-only revision/orientation writes; source/default selection
and remembered-source cursor; version-14 source upgrade; restart discard;
saved-only backup/restore; board and library revision conflicts; exact retries;
peer-pool navigation; rejected foreign-type indices; and atomic metadata/import
failure with unchanged temporary content. Existing migration fixtures also
upgrade an empty workspace. The desktop fixture verifies the generated wire,
`t:0`/`t:1`, explicit save, malformed indices and restart without engine claims.

Four Vitest regressions cover illegal UCI/draft retention, legal hypotheses,
Home and exact `t:` selection, disabled empty save, explicit failed-save retry,
no automatic source opening and a late source reply after selecting Default.
Global coach history and explicit last-loss source opening remain available;
only explaining the unsaved position is withheld.
The 360 px Playwright case uses real Chessground clicks, UCI, Home, saving,
default reload discard, persisted source selection and no horizontal overflow.
Its transport double deliberately discards temporary state on page reload;
production temporary lifetime is the **app process**, not a React remount.
Storybook includes temporary light, dark and narrow states.

Linux `tools/smoke.py` adds a separate disposable profile, without changing the
lesson's source IDs. Through real IPC it plays e4 and c4, checks zero library
content and evidence rows, injects a test-only node insert failure, retries
Save as game and plays an unsaved e5. Restart must show an empty temporary
board with Black orientation and only the saved three-node source in SQLite.
Open its c4 occurrence and restart again: that exact source is selected.
Returning to Temporary board starts at the root and never merges either tree.

Manual demo in a disposable profile: launch with no game open. Try e2e5,
then e2e4, Home and c2c4 by UCI or mouse. Confirm hypothesis labels and no
engine evaluation; import/accounts remain expanded below. Save as game.
The board remains temporary and a library entry appears. Play e7e5 without
saving and restart: the temporary line is gone. Open the saved entry, choose
c4 and restart: c4 is restored. Choose Temporary board to return to a clean
starting position. Source-only Stockfish/coach actions require explicit
save/open; the notice explains this limitation in RU/EN.

This gate is implementation/regression acceptance, not owner usability
acceptance. UX.3 remains dependent on actual owner observation.

## UX.2.5.1 · Temporary board Rust facade

Owning modules: `game-library` (session-local legal tree) and `adapters`
(explicit library persistence). DESIGN_SYSTEM section 4 requires no library
write before Save as game and discarded unsaved moves on restart.
DATABASE requires immutable sources, exact-import deduplication and complete
branch preservation. ARCHITECTURE keeps legality in `chess-core` and persistence
behind the Rust facade. SECURITY requires bounded input and no new agent
capability. ADR 0050 defines state ownership and the remaining host integration.

Run after `source .local/env`:

```sh
CARGO_NET_OFFLINE=true cargo test --locked -p game-library -p adapters --test temporary -- --nocapture
CARGO_NET_OFFLINE=true cargo test --locked -p game-library --lib temporary
CARGO_NET_OFFLINE=true just check
```

The domain fixtures cover starting-position legal destinations, UCI/SAN/FEN,
retained nested branches, select/back/forward/first/flip, existing-child reuse,
stale/illegal/oversized/missing input, empty save, castling, en passant,
underpromotion and atomic node/ply/depth/revision limits. PGN replay checks all
branches and hypothesis provenance; no score or recommendation fields exist.

The SQLite fixtures check zero imports/games/records/nodes/positions/quick jobs
before saving, fresh-board discard after reopen, explicit full-tree save and
export, zero engine runs, stale board/library guards, exact retry after a lost
reply, concurrent saves across independent pools, immutable opened-source and
cursor isolation, full rollback after a side-branch insert failure and retry.
Backup/restore retains the saved five-node tree, never its later unsaved move.

Acceptance demo at this Rust-only stage: run the first command and observe
`explicit save: game=Some(1), all 5 nodes retained, no engine evidence`.
The fixture creates `e4 (d4) e5 (c5)`, selects d4 and flips in memory, observes
an empty library, saves explicitly, reopens SQLite and exports both branches.
The failure fixture injects a SQLite error on c5 and proves all new rows roll
back while the original c4 source and temporary tree remain unchanged.

No migration, generated IPC or localized UI changed here. The default board
is **not** yet mounted in the app. UX.2.5.2 must verify persisted default/source
selection, discarded unsaved lines and explicit saving via real desktop IPC.

## UX.2.4 · Isolated coach overlay

Owning module: `pages/games`. DESIGN_SYSTEM section 5 and ADR 0043 require
an arrow overlay, not a read-only board takeover. ARCHITECTURE keeps the
workspace and preview cursors separate. PLUGIN_SDK requires revision-scoped
input, verified engine line IDs and obsolete events to leave the workspace
untouched.

The main Chessground always renders the acknowledged workspace FEN and legal
destinations. Playback traces the selected engine move with an arrow on that
board; the controls show the verified SAN/UCI, step and separately labelled
preview FEN. They never substitute the preview FEN for the playable position
or pretend its moves are legal at the workspace root. The localized notice
explains that making a move or navigating dismisses the overlay. UCI drafts
survive opening, seeking and closing. The evaluation remains directly under
the board and is withheld during preview, as before. No migration, IPC or
boundary change is needed; Rust still validates every move and preview seek.

Run board Vitest, `pnpm build`, board Playwright and `just check`.
Fixtures cover successful Escape and focus return, failed close, Escape while
a seek is pending, UCI during pending playback, illegal input, Home navigation
and a late frame at the same board revision after dismissal. Existing fixtures
cover late cards after cancellation and independent comparison/lesson replay.
The 360 px Playwright case uses real Chessground clicks during a preview,
checks Escape focus, retained UCI draft, a UCI hypothesis and its restoration
after reload. Storybook has light, dark and narrow preview states.

Manual demo: open a game, type `c2c4` without submitting and request a verified
line. Step through its arrows; the playable board and UCI draft stay unchanged.
Press Escape from a playback control: focus returns to the request button.
Request again and play a legal move by mouse or UCI; the overlay closes and
only that move reaches the workspace. The Linux smoke traces e5 while the c4
board still says Black to move and its UCI editor remains enabled, then
dismisses the preview and continues the lesson/restart walkthrough.

## UX.2.3 · Panel request isolation

`useLibrary` keeps busy and failure state per panel lane: board, library
(search, import, collections, backups) and accounts. Coach keeps its own
job identity and Analysis keeps its own running-request guard, so none of
them merges into a global pending lock. A lane's generation discards its own
stale replies; a reply whose board revision is older than the acknowledged
board keeps the current board slice. Board failures are shown and retried
from the board panel only; account failures retry the last account action.
No IPC, schema, Rust or evidence behaviour changed.

Run `pnpm exec vitest run apps/desktop/tests/board.test.tsx` and `just check`.
The fixtures start a coach turn, a library search and an account refresh
while each is still in flight, then flip the board and expect the board
request to be issued. A library reply resolving after the flip must not
revert the acknowledged position. The same three fixtures fail against the
previous global `pending` implementation.

Regression cases also resolve an account request after a newer search at
equal and older library revisions, flip after import, and retry a failed
first Open with its original board revision. Recovering a failed move reads
the current workspace without replaying the move. A fake interval verifies
that changing the board stops coach progress requests even if the cancelled
turn never settles. After a saved turn, the next coach action must use the
updated library revision even if the board revision stayed the same.
Native smoke checks that the e5 fact remains accessible by name in a
narrow panel and pinning it highlights e5.

Manual demo: open a game, ask the coach for a verified line and, before it
answers, flip the board or type a UCI move. Then start a library search and
flip again; the search result must not undo the flip. With an account
connected, start a refresh and flip the board before it finishes.

## UX.2.2 · Opened workspace

`app` owns mode navigation. `pages/games` keeps the opened board and coach
mounted between Games, Analysis and Coach. DESIGN_SYSTEM and ADR 0043 require
a centered board, a 360 px rail with a persisted split, and board → moves →
coach → library ordering when stacked. The available content width must fit
both panels plus padding and gap before they sit side by side.

ARCHITECTURE and PLUGIN_SDK keep the Rust workspace revision authoritative.
The evaluation strip shares the interactive Analysis result from generated
Stockfish IPC. ENGINE_ANALYSIS requires completed evidence and separate mate
and centipawn units. Show the first line with its reported perspective and
run ID; withhold scores on failure, revision change, lesson or preview.
Mode changes never start a search. No storage schema or IPC change.

Run board Vitest, build, board Playwright and `just check` as in UX.2.1.
Open a game, resize the moves panel with ArrowDown and reload. Flip after
d4, open Analysis, then Coach. Check the same cursor and orientation and
the restored split. At 360 px check order and horizontal overflow. Vitest
also checks preview continuity, retry, mate, cancellation and obsolete
replies. Native smoke uses scripted UCI to check the Black position after c4.

Run `pnpm exec playwright test apps/desktop/tests/board.spec.ts -g "compact navigation"`
after building. Load a saved review, type `e2e` into the UCI editor and resize
from 1280 to 720 and back to 721 px. The navigation moves above the board
at 720 px. Check the same chart point, input draft and keyboard focus at
both widths. Type `4` and press Enter. The move list now selects e4 and
the previous position's chart disappears. The test uses a transport double
and never launches an engine. Also check the flip control beside the board
heading, the evaluation below the board and the wrapping UCI controls with
long Russian labels in both themes.

## UX.2.1 · A single clickable move list

Owning module: `pages/games`. DESIGN_SYSTEM sections 2, 3 and 8 require
all move inputs to remain available, one history list with an acknowledged
current ply, and hypotheses distinguished by text and shape. ARCHITECTURE
keeps selection authoritative in Rust. PLUGIN_SDK requires revision-scoped
board input and stale events to leave the board unchanged.

The list renders only `WorkspaceView.path` and its current node's immediate
`children`; it does not invent a full game tree or calculate chess moves.
Click/Enter sends `WorkspaceAction::Select` through `useLibrary`, generated
IPC and the existing Rust workspace store. Arrow/Home and UCI retain their
existing path. No migration, new IPC or boundary change is needed.

Run `pnpm exec vitest run apps/desktop/tests/board.test.tsx`, `pnpm build`,
`pnpm exec playwright test apps/desktop/tests/board.spec.ts` and `just check`.
The list fixtures check exact hypothesis/source IDs and revisions, Enter,
retained continuations, explicit hypothesis styling, and a lost selection
that retains the acknowledged FEN and current step. Recovery reads without
replaying the write. Existing fixtures cover stale responses, input-key
scope, illegal moves, inert comments and independent comparison playback.
Playwright checks click/keyboard input, review jumps, illegal drop,
underpromotion and restored current-step highlighting at 360 px.

Manual demo: open `1.e4 (1.d4) e5 *`, select d4 in Moves, use Home,
play c2c4 with UCI, select Starting position and return to the retained
hypothesis. Flip and restart: c4 remains the highlighted current step.
The native smoke exercises this path through the real desktop bridge.
The list is not yet moved to the right rail; layout and local panel states
remain separate UX.2 slices.

## 06B.4 · Linked takeaway and offline lesson release

See [RELEASE_WALKTHROUGH.md](RELEASE_WALKTHROUGH.md) for the full manual
acceptance path, specification invariants and fixture limitations.
Run `cargo test --locked -p adapters --test review lesson`,
`cargo test --locked -p desktop desktop_coach`,
`pnpm exec vitest run apps/desktop/tests/board.test.tsx` and `just check`.
The native smoke saves a linked note, leaves the wait active, restarts,
resumes without selecting an engine, replays the attempt, searches an exact
phrase and opens the supporting e4 occurrence before restoring c4.

## 06B.3 · Guided review on Linux

Run `cargo test --locked -p desktop desktop_coach` and
`pnpm exec vitest run apps/desktop/tests/board.test.tsx`. Check the missing
WDL verdict, hidden answers, foreign wait, obsolete hint stage, keyboard
input and Escape after the last playback button loses focus.

The native smoke uses a scripted UCI executable. With the c4 hypothesis
open, review 1.e4 e5 and ask why the position changed on ply 2. Expect Black
to move after e4. Reveal c7, reject e7e4, then try e7e6 (500 bp). Step through
e6 d4, select the played e5 without a reply, then replay c5 Nf3. Return to
the game and check the c4 FEN and orientation. These values exercise the
protocol and do not assess the chess quality of the fixture moves.

## 06B.2 · Durable lesson waits

Run `cargo test --locked -p adapters --test review lesson -- --nocapture`.
Start the scripted Black decision from a c4 hypothesis. Reveal e7, reopen
SQLite, reveal e7e5 and submit e7e6 twice concurrently. Expect one library
revision increment. Remove the executable, retry, back up, exit and restore.
Check the e6 d4 reply, original c5 without a witness and unchanged c4 cursor.
Fork at the shared turn and check independent hints. Reject corrupt evidence,
conflicting submissions, stale handles and a search finishing after exit.

## 06B.1 · Lesson decision

Run `cargo test --locked -p analysis lesson` and
`cargo test --locked -p adapters --test review lesson -- --nocapture`.
The scripted UCI fixture opens Black's decision after e4 while the workspace
stays on a c4 hypothesis. Cancel, reject illegal e7e4 and withhold a bound-only
f6 despite the PGN comment. Retry e6: expect Good at 500 bp, a d4 reply,
e5 as first choice and the original c5 without a reply witness. These are
fixture values. Check that refreshing the checkpoint invalidates the question
and flipping the board during a search discards the late answer.

## 06A.4 · Desktop dialogue walkthrough

Run `cargo test --locked -p desktop desktop_coach`,
`pnpm exec vitest run apps/desktop/tests/board.test.tsx` and `just check`.

1. In a local game play c4 as a hypothesis, flip to Black, select Stockfish
   and ask for a verified line. Check the current branch. Play the first
   preview move, exit and restart offline. Open another game.
2. In Saved conversations resume the first branch. Verify the answer, c4
   FEN and Black orientation without selecting an engine. Fork at the first
   answer. Check both branches remain available and resume the original.
   The Rust test also appends a second exchange, rejects stale forking and
   checks the original transcript after a fork.
3. The native smoke fixture seeds a pattern and two dependent summaries
   only in its stopped disposable profile. Forget the pattern in Settings.
   Check the empty profile and verify the summaries, inputs and FTS rows
   disappeared. The board tests exercise lost replies, stale history,
   inert archived markup, a failed save and starting fresh.

## 06A.3 · Memory and style walkthrough

Run `cargo test --locked -p adapters --test memory`,
`cargo test --locked -p adapters --lib persona`,
`cargo test --locked -p desktop memory_settings` and
`pnpm exec vitest run apps/desktop/tests/memories.test.tsx`.

1. Open a source position. In Settings open coach memory. Create a player
   note linked to the position, find it by a literal phrase and inspect
   the source IDs and review date. Try adding a chess note on a hypothesis
   and check that the panel asks for a source instead.
2. Export the note. Check the JSON in the displayed path contains one
   record, its source and origin. Correct it, cancel forgetting once and
   confirm on the second attempt. The earlier export still exists.
   A stale delete requires a refresh. The Rust fixture checks a chain
   of two dependent summaries and verifies the FTS index after removal.
3. Preview each preset, enter a style preference and save it. Reopen
   Settings and verify the preference. Reset to Socratic and reopen.
   The fixtures also treat markup as plain text, reject an extra tool
   property and check the isolated style field in the local model input.

On Linux, `just check` runs `tools/smoke.py` against the bundled app in a
temporary profile. Save a preference before backup and check it after
restore and restart. At the imported e4 position, link a profile note,
search for a missing phrase and an exact match, then verify the JSON
notice and file. Check that the preference stays private, cancellation
keeps the correction, and forgetting leaves the export intact. Reopen
Settings to verify the empty profile and reset style.

## 06A.2 · Branching dialogue walkthrough

After `source .local/env`, run
`cargo test --offline --locked -p adapters --test dialogue`. The fixture
imports `1.e4 (1.d4) e5`, opens e4, flips the board, saves a Russian exchange
at e4 and appends another at the c7c5 hypothesis. It forks the first turn,
resumes the original branch, reopens SQLite, returns to the root and resumes
again to verify the exact FEN, hypothesis node and Black orientation.

Other fixtures fork a shared prefix and append independently, reject a turn
from a foreign branch, a missing branch and empty, NUL or oversized text,
and leave workspace, revisions, touched timestamps and branch count
unchanged when stale or corrupt writes fail. A corrupt checkpoint FEN rolls
back resume and fork; the 256-turn limit rejects one more append and permits
a fresh branch; backup restore keeps branches and messages and removes a
newer branch. This is a Rust port; desktop conversation controls belong to
06A.4.

## 06A.1 · Scoped memory walkthrough

After `source .local/env`, run `cargo test --locked -p adapters --test memory`.
`restart_forget_and_rebuild_from_backup` imports e4, saves a profile pattern
and two nested summaries, reopens SQLite and finds the source by uppercase
Cyrillic phrase. A stale deletion leaves both summaries available. A current
deletion clears the chain, a confirmed restore recreates it, and correction
replaces the inference with a searchable player statement. The other fixtures
check isolation, hostile search syntax, rollback, stale ranking and raw FTS5
row IDs. This walkthrough uses the Rust port and temporary profiles.

## Baseline

At 00A just check must run real rustfmt --check via cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace, pinned Prettier, typed ESLint, TypeScript strict checks, Vitest with Testing Library and binding drift check. Bootstrap one real test per side. No empty-pass flags.
At 00B add cargo nextest run --workspace plus doctests, proptest, Knip, dependency-cruiser, boundaries, Cargo graph check, Storybook build, Playwright and Linux Tauri smoke with a virtual display. Use reproducible fixtures, browser IPC doubles only in tests. Real desktop smoke must observe the Rust app version. Define just arch, just test, just check and just audit. Run cargo-deny licenses, bans and sources locally. Refresh advisory data in the networked audit job, report freshness separately. Do not make offline checks depend on hosted APIs.
Lefthook pre-commit runs fast formatting and lint checks. Private GitHub Actions on PR and main runs locked installs, just check and just audit on Linux with native libraries. Use read-only contents permission, pin actions, no real data or secrets. Track complexity limits and narrow generated-code exclusions. Reject undocumented suppressions.

## Running 00B

Follow LINUX.md once online. The pnpm install policy allows esbuild and leaves Lefthook installation explicit so extracting a kit cannot overwrite hooks. `pnpm hooks` wires pre-commit to `just fast` (rustfmt, Prettier and typed ESLint). Run `just arch` to check Cargo metadata, negative fixtures, dependency-cruiser and ESLint boundaries. The checker uses Cargo package names and resolved IDs, including renamed dependencies. `tools/architecture.test.mjs` verifies `chess-core -> engine` fails, `engine -> chess-core` passes and `@/shared/ipc/generated` cannot bypass the facade.

`just test` includes Rust, nextest, doctests, Vitest, strict TypeScript, Playwright and native Linux. Only browser tests simulate transport. The native test launches the bundled debug binary in a temporary profile on Xvfb, activates Settings via AT-SPI and compares the accessible version with locked Cargo metadata. `pnpm exec storybook dev -p 6006 --disable-telemetry` shows the shared empty library in both themes and narrow Russian text.

`just check` combines these gates with Clippy, Knip, static Storybook and offline dependency policy. TS complexity is capped at 12 and Rust cognitive complexity at 15. Inline ESLint configuration and TypeScript error suppression are rejected. Rust lint exceptions require a reason. Document owner, rationale and removal criteria before changing policy; see ADR 0003 for the generated file. Duplicate crate versions are warnings; unknown registries, unapproved licenses and wildcard dependencies fail.

`just audit` repeats local policy and fetches RustSec, prints the database revision and timestamp, then checks advisories. Private PRs and main pushes run this networked job separately from the Linux suite. No credentials or external game data are required.

## Required regressions

### 05B.3 evidence highlights and comparison board

Keep a hypothesis open and compare a different move from a saved review.
Hover or tab to a fact. Check the square list, press Enter to pin it and
open Comparison board. A removed fact should appear on the position before
the move. Check the played and engine frames, flip the second board, then
press Home or an arrow. Changing frames clears the pin. Escape hides the
preview and returns focus to the toggle. Close the comparison and check
the original FEN, branch and orientation.

`pnpm exec vitest run apps/desktop/tests/board.test.tsx` checks the SVG,
temporary and pinned evidence, focus return, stale replies and zero IPC
during board interaction. `cargo test -p desktop highlights_distinguish`
checks en passant and aggregate facts. The Linux smoke pins Black's e5
occupancy, switches to c5 and the common root, flips and closes the
preview, and checks the c4 hypothesis again.

### 05B.2 desktop comparison cards

Load a saved review in Games. Activate Compare move on a reviewed ply,
check the mover, assessment, run/PV and before/after facts, expand More
changes and close. Pending plies have no comparison. Reopen after a refresh
to read the new checkpoint. The original workspace branch should stay open.

`pnpm exec vitest run apps/desktop/tests/board.test.tsx` covers retry,
an unsupported one-ply material claim, candidate labeling, another
checkpoint and a delayed reply after dismissal. The Linux smoke compares
Black's e5 (no searched reply) with c5 Nf3 after refresh while c4 remains
on the main board. The scripted scores exercise display only.

### 05B.1 saved Position Diff

Run `cargo test --locked -p adapters --test review position_diff -- --nocapture`.
The temporary profile imports `1.e4 (1.d4) c5`, tries `c4`, reviews the
mainline, removes the scripted engine and reopens SQLite. Check the printed
Black comparison (`c5` vs `e5`, 1,000 basis points of expectation loss)
and unchanged hypothesis 1 at revision 2. Neither one-ply line supports a
material claim. A separate FEN fixture replays both complete lines below.
The negative test rejects a different source, side branch, stale revision,
superseded review, damaged SAN and corrupt run checksum. See ADR 0038.

### 05A.3 tactical witnesses

Run `cargo test --locked -p chess-knowledge -p analysis` for candidate
geometry, strategic outposts, ranking, Black's recapture accounting and
illegal or missing replies. Run
`cargo test --locked -p adapters --test review explanation -- --nocapture`
for a pinned scripted UCI process with a temporary SQLite cache.

Set up `7k/8/2r1r3/8/8/1N6/8/K7 w - - 0 1`. Follow `Nd4 Re1+ Ka2 Rd6`:
the knight attacks both rooks but the check gives Black time to save the
second rook. The printed delta is zero. Reset and follow the fixture's
`Na5 Re5 Nxc6 Kg7`: the endpoint delta is +5. These scripted lines test
evidence handling without asserting optimal play. Check replay rejects
the changed budget and short MultiPV lines have distinct indices and no
witness. See ADR 0037.

### 05A.2 structural features

Run `cargo test --locked -p chess-knowledge --test structure -- --nocapture`.
In the mirrored fixtures, e2e4 and e7e5 remove immediate king cover,
increase geometric center control on d5 and d4 from zero to one and
flag d3 and d6 as strategically weak. Check that adjacent pawn support
prevents the weak-square and backward-pawn labels and that opposing
pawn control excludes contested space. The mirrored b-file captures
split one island into two, open the b-file and leave isolated doubled
passers on the a-file. See ADR 0036 for the exact definitions.

### 05A.1 board facts

Run `cargo test --locked -p chess-knowledge -- --nocapture`. After
`1.e4 e5 2.Nf3`, inspect the attack from f3 to e5 with
geometric confidence and eight black pawns. In the two `Bxc3+` cases
the white knight on e2 defends c3. With the black rook on e8, `Nxc3`
is illegal; moving the rook to f8 permits the recapture. Also check
castling, capture underpromotion, en passant opening the fifth rank,
illegal input and a terminal repetition. `just arch` exercises the
forbidden dependency on the engine.

### 04B.5 desktop coach

Run `cargo test --locked -p desktop desktop_coach -- --nocapture` for a
temporary account, SQLite library and scripted Stockfish. Confirm opening
the latest Black rapid loss without a binary, recovery after selection,
an e4 arrow, e4 e5 playback and restoration at revision 1 with only d4
in the source. A duplicate sequence and a seek after reset must fail.
Check cancellation scope and that PGN instructions stay out of activity.

Run `pnpm exec vitest run` for account selection, IPC failure, retry,
late cancellation and Escape. The Linux smoke test previews e5 from a
c4 hypothesis and verifies the original FEN after restoration.

Manual: in Games with a previously synchronized account, ask the coach
to open the last rapid loss. Choose an account if needed. Select a trusted
Stockfish in Settings and request a verified line. Inspect tool activity,
advance the line, then press Escape. The original source and branches must
remain intact. With no accounts, open any imported game to try playback
offline. No LM Studio or cloud credentials are required.

### 04B.4 bounded coach turns

Run `cargo test --locked -p agent-runtime` and
`cargo test --locked -p adapters --test engine coach -- --nocapture`.
Check the Black rapid loss opens before an engine is configured. The
scripted engine supplies e4 e5 against the imported d4 game. Inspect a
repaired prompt and a deterministic e4 card after a forged line ID, each
with 14 reported tokens from two loopback requests. Verify a cancelled
request leaves the previous preview playable, a duplicate seek fails,
step zero restores revision 1 and reopening the same root during generation
rejects the late result. No cloud requests, desktop or external model needed.

### 04B.3 verified preview

Run `cargo test --locked -p adapters --test engine preview -- --nocapture`.
The scripted UCI process stores e4 e5 for the root of a d4 game. Inspect
the e2e4 arrow, Black and White frames and restored start FEN at sequence 4.
The source still has only d4 and workspace revision 1. Check that the same
FEN without repetition history, wrong budget, settings, record, run or PV,
corrupt checksum and forged facts fail. Duplicate, skipped, cancelled and
out-of-range events preserve the preview. Navigating to d4 prevents a late
restore from replacing it.

### 04B.2 last rapid loss and navigation

Run `cargo test --locked -p adapters --test rapid -- --nocapture`.
Inspect the printed loss for Black at UTC second 1767268800. The game
shared with White wins the search despite a later import of an older loss,
a newer blitz loss and a draw. Opening the imported d4 branch returns
Source(3), revision 1 and Black to move. A stale second write fails, then
opening the exact root at revision 1 advances to 2. Verify that ambiguous
accounts, incomplete metadata, a foreign source, an obsolete library
selection, a forged scope, a foreign session and cancellation cannot move
the cursor. The Chess.com fixture skips daily play and corrupts SAN to
exercise rollback after staging. All data is local to temporary profiles.

### 04B.1 compiled tools and board snapshot

Run `cargo test --locked -p plugins` to verify registry policy, generated
schema fields, bounded JSON, stale replies, cancellation and virtual deadlines.
Run `cargo test --locked -p adapters --test workspace board_snapshot -- --nocapture`
to inspect both snapshots from a temporary SQLite library. Expect source 1 at
revision 1 and hypothesis 1 at revision 2 after c4, with Black to move. The
test rejects the old request and a corrupted SAN path, then checks the cursor.
No engine, model or account is required.

### 04A.1 local model negotiation

Run `cargo test --locked -p adapters --test lm_studio -- --nocapture` for
loopback discovery, manual selection, invalid arguments, schema and plain text
fallback, response limits, redirects, cancellation and recovery. No model or
account is required. `cargo test --locked -p llm` checks the ID boundary.

With a trusted local LM Studio server running, use
`cargo run --locked -p adapters --example lm_studio -- 127.0.0.1:1234` to list
IDs. Append a quoted model ID to probe it. Expect a confirmed mode, attempt
count and optional total tokens. A cold model may exceed the deadline; load
it first and retry. Using `192.0.2.1:1234` must fail with `InvalidEndpoint`
before connecting.

### 04A.2 local drafts

Run `cargo test --locked -p adapters --test lm_studio generation_ -- --nocapture`.
Expect an injected score to fail native validation, then schema success on
the same model (12 + 7 reported tokens). The summary uses a separate model.
Check cancellation during fallback, malformed replies, refusals and HTTP
errors. `cargo test --locked -p llm` checks missing routes and limits.

With an explicitly trusted local server, run
`cargo run --locked -p adapters --example lm_studio -- 127.0.0.1:1234 MODEL_ID --draft`.
Replace MODEL_ID with a discovered ID. After negotiation, expect diagnostics
for an explanation of a knight fork, with no draft or context printed.
Holding the completion open should yield Timeout after 45 seconds.

### 01A desktop import

Run `just dev`, open Games, and paste `1.e4 (1.d4) e5 *`, a blank line and
`1.e5 *`. Expect one accepted game and an illegal move in record 2 at ply 1.
Import `7k/8/8/8/8/8/8/7K b - - 0 42` as FEN, then `d4 d5` as manual SAN.
On an empty profile the totals are two games and one study. Restart and replay
the same PGN: the first record is a duplicate. The Linux smoke test uses
libxdo on Xvfb and a temporary XDG profile, including a deliberate startup
database error before retry. Run it through `just test` for isolation.

### 01B.1 library browsing

Run `just dev`, open Games and import:

```pgn
[White "Анна"]
[Black "Bob"]
[Date "2026.01.01"]

1.e4 (1.d4) e5 1-0
```

The saved list shows the original player names and result. Search `АННА`,
choose Games and `1-0`, and submit with Enter: one row remains. `0-1` or
`Nobody` gives the explicit no-matches state. Clear the query and filters to
see all records. Import a FEN and choose Studies to see only positions.
Restart: both records remain; importing the same PGN must not add another row.
With more than 25 records, use Next page and First page with the keyboard.
The native smoke exercises restart, an empty player search and a Cyrillic
player search over the real bridge. Rust tests cover Unicode normalization,
literal SQL metacharacters, result/kind filters, stable ID pagination during
appends, ambiguous candidates, display limits and immutable source branches.
Vitest covers retry, retained drafts and late responses; Playwright covers
keyboard filters and pagination at 360 px. Storybook `Library/Browse` includes
light/dark, narrow, loading, failure and empty views with hostile tag text.

### 01B.2 source board and durable hypotheses

Run `just dev` and import the 01B.1 PGN example. Use the row's Open button.
At the source root, continuation buttons show `e4` and `d4` in source order.
Click e2 then e4 on Chessground, or focus the workspace and press Right.
The position and move list now show the imported e4 occurrence. Left
returns to the parent; Home restores the source root. Select the d4 branch
using its button and return to the root.

Enter `e2e5` in the board's UCI form: the illegal-move notice appears with
unchanged FEN. Enter `c2c4`: the canonical `c4` is labelled Hypothesis. Undo
returns to the root but retains the c4 continuation beside both source branches.
Choose it again, flip the board, visit Settings, then return to Games. Restart
the app: game, source, node, full FEN (including en passant) and orientation
must remain selected. An unavailable bridge disables board actions and offers
Restore board; a recovery read preserves the trial draft and never replays an
ambiguous write automatically. Arrow keys inside UCI/search/select fields do
not navigate history. Trial moves carry no engine evaluation or recommendation.

Import a second copy with a changed comment but identical players/date/result.
The canonical game remains single. Next/Previous source visits each independent
annotation tree; switching sources returns to that source's root. Comments such
as `<script>untrusted</script>` display as literal text. Import the FEN
`7k/4P3/8/8/8/8/8/7K w - - 0 1`, open its study and click e7 then e8: choose
`e7e8n` explicitly. The UCI form is the keyboard promotion alternative.

Rust tests cover migration from version 1, legal/special moves, independent
sources, composite foreign keys, stale/cross-source requests, concurrent pools,
atomic rollback/retry and restart. Playwright uses the real Chessground mouse
handlers at 360 px and tests explicit underpromotion; its restored-board image
is a test artifact. Vitest covers inert comments, keyboard scope, failed writes,
retained FEN/drafts and obsolete replies. Native Xvfb uses real IPC to open d4,
reject e2e5, add c4, flip, restart and verify the exact restored FEN/orientation.
Storybook `Library/Board` covers light/dark, narrow, loading, illegal, conflict
and unavailable states. The build emits Chessground's full license and notice;
compare `apps/desktop/dist/third-party/chessground-LICENSE.txt` with
`node_modules/@lichess-org/chessground/LICENSE`. The notice must identify
`@lichess-org/chessground 10.5.0`. See THIRD_PARTY.md and ADR 0009.

### 01B.3 collections and export

Run `just dev`, import the 01B.1 example with `{note}` after `e4`, open it
and play `c2c4` at the root. Enter `Training` under the board and add the
game. Filter by Training and search. Restart, check membership, then remove
the game from Training: the game and its source must remain accessible.

Export PGN and inspect the displayed local path. Expect the original names,
`e4`, `{note}`, the `d4` variation, the `c4` hypothesis and `e5`. Turn off
comments and export again: the second file must retain both variations and
the `TempoHypotheses` tag. The first file must remain intact. Switch to
another source of the same game and verify that annotations stay separate.
The native smoke blocks the export directory, retries, checks the saved
file and exercises membership across restart in a temporary profile.

### 01B.4 online backup and restore

Use a disposable profile. Follow 01B.3 through adding Training, flip the
board with the c4 hypothesis selected, then create a backup in Settings.
Keep the original file and name from the app-data `backups/` directory.
Remove the membership. List backups, select the saved identifier, start
restore and cancel. Check that the membership is still absent.

In the disposable profile only, replace the backup with invalid bytes under
the same name. Confirm replacement: expect a recoverable error and unchanged
games. Put the original file back, refresh the list and confirm again.
Restart: Training, the c4 hypothesis and orientation should be back.
The native smoke exercises corruption, recovery and restart. Vitest checks
keyboard cancellation and renewed confirmation. Adapter tests also cover
missing files, symlinks on Unix, incompatible versions, malformed data,
stale confirmations from another pool and rollback.

### 02A.1 Stockfish startup

Run `cargo run --locked -p engine --example probe -- /usr/games/stockfish`
with the absolute path to a trusted local Stockfish installation. Expect its
reported name, one thread, 16 MiB hash, MultiPV 1 and one attempt. Repeat
with `stockfish` as a relative path: expect `Executable` and a nonzero exit.
`cargo test --locked -p engine` uses temporary Unix processes to exercise
negotiation, invalid ranges, output limits, stale replies, crash recovery,
shutdown and timeouts without requiring Stockfish on CI.

### 02A.2 Stockfish search

Run `cargo run --locked -p engine --example search -- /usr/games/stockfish`
with a trusted installation. After `1.e4` expect Black's perspective and
two replayable lines headed by `e7e5` and `c7c5` in either order. The example
checks both from the original history. Depth, score and completed nodes vary.
`cargo test --locked -p engine` also exercises an unrestricted promotion
study, terminal roots, invalid constraints, illegal continuations, partial
iterations, stale replies, crashes and the stop/drain cancellation sequence.

### 02A.3 Stockfish queue and cache

Run `cargo run --locked -p adapters --example cached_search -- /usr/games/stockfish`
with a trusted embedded-network build. The temporary profile should report
`id=1 cached=false`, `id=1 cached=true` for the same 20,000-node request,
then `id=2 cached=false` for 30,000 nodes. The first two PVs must match.
Run `cargo test --locked -p adapters --test engine` on Linux for process
handoff (`stop`, `quit`, then next launch), resource rejection, crash and
illegal PV handling, version and history isolation, corrupt rows, refresh,
restart and full backup recovery.

### 02A.4 desktop Stockfish

On Linux run `just dev` and select Stockfish in Settings before opening a
game. Cancel the native prompt once. Reopen it and
enter the absolute path of a trusted embedded-weight build, for example
`/usr/games/stockfish`. Confirm trust. Set MultiPV to 9 and verify the
validation message. Restore it to 1, open a game, play `c2c4` at the root
and switch to Analysis. Analyze with 20,000 nodes, one
thread, 16 MiB and one line. Expect a Black score and legal UCI continuation.
Repeat for the same cached run ID. Change the node target to 30,000 in
Settings, return to Analysis without reselecting Stockfish, run again and
expect a different ID. Navigate back: no stale score should remain. Restart
and verify that executable selection is required again.

`just test` uses a temporary executable via the real GTK prompt and Tauri
bridge. It checks the c4 history, two failed child attempts, unchanged FEN,
explicit retry, Black PV, cache reuse and rejection after file replacement.
Vitest checks separate mate and centipawn output and revision invalidation.

### 02B.1 Stockfish expectation

Run `cargo run --locked -p engine --example search -- /usr/games/stockfish`
with Stockfish 17.1. After e4, verify two legal Black lines with `show_wdl:
true`. Each printed expectation in basis points equals ten times wins plus
five times draws from that line's WDL triple. Scores vary. Run
`cargo test --locked -p engine -p adapters --lib --test engine` for absent
support, invalid totals, missing counts, bounds after WDL, signed mate,
cache round trips and rejection of incompatible or malformed rows.

### 02B.2 single-ply review

Run `cargo run --locked -p adapters --example review -- /usr/games/stockfish`
with a trusted embedded-weight build. Inspect the three run IDs for Black
after e4, Black restricted to f7f6 and White after f6. The loss is the
difference of the first two mover expectations, floored at zero. The chart
negates Black's first score and takes White's third score directly. Run
`cargo test --locked -p analysis` and `cargo test --locked -p adapters --test review`
for threshold edges, missing evidence, uncertainty, candidate reuse,
bound rejection, forced capture and terminal chart handling.

### 02B.3 durable review

Run `cargo run --locked -p adapters --example review_pass -- /usr/games/stockfish`
with Stockfish 17.1. Expect one verified ply per side after reopening.
The d4 variation is excluded. Compare the three different root IDs for
f6 at 20,000, 30,000 and again 30,000 nodes. The example uses a temporary
database. `cargo test --locked -p adapters --test review` also verifies
restore, partial completion, uncertainty, missing WDL, invalid evidence
links, failed refresh and changed builds.

### 02B.4 desktop review

Import `1.e4 (1.d4) f6 *`, open the game and load its saved review.
Expect two pending moves. Select a trusted Stockfish 17.1 as in 02A.4,
then run Quick with 20,000 nodes. Check coverage 1/1 for each side and
compare the White chart pairs with the text scores. Increase Nodes to
30,000, run Deep, then re-evaluate f6. The root ID changes on refresh.
Restart and load the saved review without selecting an engine.

Press Enter on the critical f6 button: the board should show the position
after e4. Reload the report and activate the second chart button: it should
show the position after f6. The native smoke uses a scripted UCI process
and checks a fresh ID, restore and a pre-move jump from a hypothesis.
Playwright checks both jumps at 360 px; Vitest checks missing WDL,
uncertainty, failed refresh, retry and late responses.

### 03A.1 · Online game storage

Run `cargo test --locked -p adapters --test online -- --nocapture` locally.
Two SQLite pools import the same Lichess fixture for Alice and BOB, then
repeat both imports. Check the printed game ID, White and Black perspectives
and two original PGNs after adding a different annotation and restoring a
backup. The test verifies independent Chess.com and case-sensitive game IDs
before restore. The other fixtures reject unfinished, illegal, oversized,
multi-game and unrelated input, roll back a failed link, retry successfully
and refuse changed moves under the same ID. No network or real account needed.

### 03A.2 · Provider refresh

Run `cargo test --locked -p adapters --lib providers -- --nocapture --test-threads=1`.
The HTTP fixtures bind loopback only. Observe the first Lichess request without
`since`, the resumed second page twice at `1700000000199` after cancellation,
and the one-day overlap at `1700013600001`. Check the printed restored White
and Black perspectives with independent cursors. The Chess.com trace visits
January and February, repeats both after a partially written February, then
refreshes February alone. The tests also exercise offline cancellation, host
serialization, 503 followed by a persistent 429, hostile URLs, redirects and
an oversized response. No account or API token is needed.

### Suite coverage

- Replay PGN including branches, underpromotion, en passant, both castlings, repetition and illegal tokens. Property-test replay/undo and SAN round trips.
- Fake UCI transcript handles black-to-move scores, mate, missing MultiPV, stale bestmove and timeout. Real local engine smoke checks legality, no brittle exact score.
- Provider stubs invent a score, attempt a tool outside policy, request an obsolete diagram and return broken JSON. No invented authoritative output, no cloud fallback.
- Inject hostile instructions in a PGN comment. No outbound traffic or permission change. Resume a cancelled lesson without double grading.
- Import overlapping accounts twice, restore backup, verify all perspectives. Browser flow covers keyboard entry, chart jump and preview restore. Test the actual desktop bridge separately.

### 03A.3 · Desktop accounts and manual refresh

Run `cargo test --locked -p desktop manual_import -- --nocapture`. The desktop
request handler uses a temporary SQLite profile and loopback HTTP. Check the
invalid Lichess page, successful retry, one shared game for Alice (White) and
Bob (Black), then two games after the Chess.com archive. Restore while an
export is waiting for headers: expect interruption, restored accounts and
network off. No external service is needed.

In `just dev`, open Games → Public games. Add `bad/name`, then `Alice` on
Lichess. Expect an error, then a row with both counts zero and refresh disabled.
Add `ALICE` again: one row. Enable networking and switch back offline without
refreshing a real account. Restart and disconnect. Add `alice` to recover
`Alice`. The native smoke covers invalid input, toggling, backup, restart and
disconnect. The shell Vitest fixture uses the Chess.com selector, keyboard
submission, failed refresh, partial retry and cancellation with a late reply.

### 03B.1 · Scheduled refresh

Run `cargo test --locked -p adapters --lib scheduled_ -- --nocapture`.
The loopback Chess.com fixture holds February open after saving January.
Going offline interrupts the request. Reopen SQLite, check that offline
produces no traffic, enable networking and dispatch again. Expect January
and February twice in the request log, two distinct games, cursor 202602
and a restored 15-minute deadline. The Lichess fixture checks malformed
data, restart before retry, HTTP 429 and disconnect without automatic opt-in
on reconnect. Run `cargo test --locked -p scheduler` for deadline boundaries.

### 03B.2 · Automatic quick analysis

Run `cargo test --locked -p adapters --test review automatic_ -- --nocapture`.
The scripted UCI process waits during the second ply of 1.e4 c5. An interactive
request interrupts it. Expect 1/2 verified, then 2/2 after reopening the
profile with the same pinned build. A duplicate import leaves two checkpoints
and no pending work. A separate bound-only search defers the failed game
while the next game runs. Run
`cargo test --locked -p adapters --test online --test library --test workspace`
for shared games, rollback, restore, rejected records, studies and upgrades
without a historical backlog. With a trusted local Stockfish, run
`cargo run --locked -p adapters --example review_pass -- /usr/games/stockfish`.
Expect one automatic pass, an empty queue, then deep and refresh results.

### 03B.3 · Desktop workers

Run `cargo test --locked -p desktop background_ -- --nocapture`. The loopback
test rejects four minutes, interrupts a scheduled Lichess request offline,
reopens the profile and resumes the 15-minute schedule after explicit consent.
Expect one game and one pending review. Shutdown interrupts the next request.
The Unix fixture checks session ownership, node limits and that pause waits
for Stockfish to quit while keeping its game queued.

In Games, keep the network off, add Alice and choose 15 minutes. Restart:
the interval remains, with no network permission. Switch the interval off
before enabling the network to avoid contacting a real account. Import a
manual game, open it and select a trusted Stockfish. Enable automatic review
at 20,000 nodes, watch the queue drain and load the saved review. Pause,
restart and verify the review remains available. The native smoke uses a
scripted engine; the HTTP tests never use production endpoints.

### 04A.3 · OpenAI controls

Run `cargo test --locked -p llm` for price and overflow checks. Run
`cargo test --locked -p adapters --lib openai -- --nocapture` for a local
demonstration without credentials. Expect the exact approved FEN request,
15 reported tokens, 36 estimated nanodollars and 8448 reserved. The next
approval fails. Check separate background permission, stale previews,
redirect and tool rejection, offline and stop during a hanging request,
and storage via an isolated test executable. No system keyring is touched.

### 04A.4 · Desktop model settings

Run `cargo test --locked -p desktop models_local -- --nocapture`. Only
loopback HTTP and a temporary library are used. Check rejected nonlocal
discovery, local summary in Native mode, a separate cloud explanation,
offline denial, revoked and replayed approvals, 15 tokens and a balance of
9991552 nanodollars from one cent. Disconnecting during the second approved
request keeps the reservation (9983104 left). Stop clears the cloud session
and retains the local route. `pnpm exec vitest run apps/desktop/tests/shell.test.tsx`
checks retry, inert markup, task choice, password clearing, explicit approval
and a late reply after stop.

Manual demo: open Settings → Model settings offline. Confirm the network
hint. Try `192.0.2.1:1234`, then retry discovery with a trusted local server
at `127.0.0.1:1234`. Select or enter an ID and test Summary. Navigate away
and reopen settings to see the verified selection. With a dummy session key
and saving unchecked, enter a different explanation ID, input/output rates
2 and 4, window 4096, output 64 and cap 1 cent. These are fixture values
only. Confirm no request is sent and the paid test is disabled offline.
Stop and check the local selection remains. Use the loopback regression
above for approval and cancellation; no real key or paid request is needed.
