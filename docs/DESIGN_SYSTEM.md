# Workspace design

These principles are normative for the desktop workspace. Implementation
changes that contradict them need a new ADR; silent layout drift is a defect.
ADR 0043 records the owner decisions behind this revision.

## 1. Board-first workspace

The daily job is a move, a decision, and a coach answer about that position.
The board, the move list, and the coach are therefore always the first-class
regions of one workspace. Library browsing, import, accounts, and settings
support that job; they never replace it.

- Three regions on a wide screen: left navigation, center board column, and a
  right rail. Persist split sizes, orientation, cursor, and whether the
  default board or an opened source is showing.
- The board is square and centered in the center column, with the evaluation
  strip directly under it. Do not squeeze panels to shrink the board below
  360 px; stack regions instead (see section 6).
- The right rail is 360 px and is split in half: moves on top, coach with
  position comments below. Analysis details (scores, lines, Position Diff,
  review) live in the right rail as an on-request section; they do not
  permanently displace the move list or the coach, and they never mount a
  second board except for a comparison or a drill, whose navigation stays
  isolated.
- Library, Analysis, and Coach are modes of this single workspace, not
  separate pages. Switching modes preserves the board, cursor, orientation,
  and coach context. Settings is a separate page. Expose only functional
  modes in navigation; future sections (Training, Openings, Statistics,
  Knowledge, Study Plan) appear only after their acceptance criteria pass.

## 2. One primary action: make a move

In an opened workspace the single primary action is playing a move. Analysis,
coach requests, comparison, and collection actions are secondary and must not
block or hide the board. Keep all existing move inputs; do not remove one to
simplify the UI:

- Drag/click on squares, with legal-move hints.
- The UCI form, always available under the board.
- Arrow keys for history and Home for the first position, except inside
  inputs, textareas, and selects.

## 3. Moves on the right, Lichess-style

The move list is a clickable list of plies, not a node selector. The current
ply is highlighted; branches are shown as continuations; hypothesis plies
carry an explicit hypothesis label. Arrow keys and Home move through the
same list. The list is the only history control: do not duplicate it with a
separate path dropdown.

## 4. Default board and temporary lines

On launch with no opened source, show the default board in the starting
position for free analysis by moving pieces, with import below it. Moves on
the default board form a session-local temporary line:

- Nothing is written to the library until the player explicitly chooses
  "Save as game". Unsaved temporary lines are discarded on restart.
- A temporary line shows no evaluation, grade, or recommendation until an
  engine run provides evidence for it. Chess legality still comes only from
  chess-core.
- Opening a source replaces the temporary line in the center column; the
  temporary line is not silently merged into the source or its hypotheses.

## 5. Coach preview is an overlay, not a takeover

A coach line is an arrow and playback controls on the main board. The board
stays playable while a preview is active; preview state is local to the coach
panel. Escape dismisses the preview and returns focus to the control that
opened it. A preview never rewrites the source, the hypothesis, or the
workspace cursor, and a stale preview reply is discarded by revision.

## 6. Center column order and narrow screens

Center column, top to bottom: board, evaluation strip, library list, import
form, accounts. Import and accounts stay expanded by default under the board
(owner decision; accepted risk: on a short window the board may scroll out
of view). Do not collapse them by default to "fix" this.

Below 720 px, stack in priority order: board with its evaluation strip,
moves, coach, then library, import, and accounts. Navigation becomes a
compact top row. The order never puts import or settings above the board.

## 7. Local states, not global locks

Busy, error, cancelled, partial, offline, retry, and stale states belong to
the panel that owns the request. A slow coach turn or analysis run must not
disable the board, the move list, or the library. Each panel shows its own
state, retries only its own action, and discards stale replies by
generation/revision instead of repainting from them. Empty, loading,
cancelled, partial, offline, retry, and stale states are all designed
states, not exceptions.

## 8. Evidence honesty in the UI

Hypotheses are visually distinct from imported lines by label and shape, not
by color alone, and carry no evaluation, grade, or recommendation until
engine evidence exists. Evaluation is never encoded solely by color. Imported
sources are immutable: playing a move creates a hypothesis branch, undo
retains the branch, and switching sources never rewrites another source's
tree. Persona and coach text grant no capabilities and never populate
evaluation, recommendation, or grade fields.

## 9. Visual and accessibility baseline

Linear-like typography with IDE panels. Use semantic shadcn tokens for
background, card, border, foreground, muted, accent, focus, and destructive
states. Define independent board and move-grade tokens in both themes. Use a
4 px rhythm, 14 px reading size, tabular scores, visible focus, Lucide icons
with accessible names, and restrained transitions. Respect reduced motion.
Provide a keyboard alternative to drag, a text equivalent for board actions,
and a flip control. Use Resizable, Sidebar, Command, Tabs, Tooltip, Dialog,
Sheet, ScrollArea, and Table where appropriate. No fabricated dashboard
data. Storybook covers both themes and long Russian strings.

Russian is the default locale; English is the fallback. Canonical SAN is the
stored form, with optional Russian display. Never parse localized display
text as stored moves.

## 10. Review and comparison

Review tabs: Overview, Guided lesson, Explore. Position Diff shows move,
grade, perspective, change in score, threats gained/lost, plan, and
comparison controls. Hover or focus a claim to highlight its evidence; click
to pin. Clear overlays on position change. The personality editor shows the
effective style and reset without exposing secrets.
