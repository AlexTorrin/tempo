# 0010 · Accepted · Collections and source PGN export

Migration 0003 adds named memberships of canonical games (including studies).
The trimmed, case-sensitive name is the collection key. Up to 128 names of
1–64 characters are available. Adding the first member creates the collection;
removing the last retires it. An import or membership mutation advances the
library revision (maximum immutable import ID plus membership change count).
`BEGIN IMMEDIATE` serializes the check and write. A rejected change returns a
fresh page. Membership filtering precedes keyset pagination.

The main-window `local_library` command accepts one action at a time. Export
checks the selected record and workspace revision in the snapshot that reads
its complete tree. Source IDs follow insertion order within each sibling group
(ADR 0006); trial children follow in creation order. The SQLite adapter resolves
the two ID spaces, and game-library writes canonical SAN and nested variations.
For line comments retained only in raw bytes, replay a temporary brace-comment
copy and match each imported occurrence. Preserve NAGs even with comments off.
Replay the output through chess-core and check parentage, SAN, NAGs and enabled
comments before writing. Reject unsupported tags, unrepresentable comments
and over-budget trees as a unit. Imported data and board state stay unchanged.

`TempoHypotheses` lists one-based SAN token ordinals in file order, counting
variations. With comments on, each trial also carries `{Tempo hypothesis}`.
PGN requires a first continuation even at a source leaf; readers ignoring the
markers can display that trial as mainline. Reimport treats a PGN as a new
source, without granting its tags authority to create review nodes. Export is
for interchange; backup and restoration are separate work in 01B.4.

Desktop writes a new timestamped file in the app-data `exports` directory
and returns its path or a localized failure. React sends no destination or
PGN body. No new Tauri capability, shell execution, remote load, plugin,
engine judgment or tactical claim is involved. Keyboard users can choose
the source, enter names, filter, remove memberships, toggle comments and
retry. Drafts remain local. Request correlation and obsolete-reply handling
follow ADR 0009.
