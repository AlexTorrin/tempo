# Quality gates
At 00A just check must run real rustfmt --check via cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace, pinned Prettier, typed ESLint, TypeScript strict checks, Vitest with Testing Library and binding drift check. Bootstrap one real test per side. No empty-pass flags.
At 00B add cargo nextest run --workspace plus doctests, proptest, Knip, dependency-cruiser, boundaries, Cargo graph check, Storybook build, Playwright and Linux Tauri smoke with a virtual display. Use reproducible fixtures, browser IPC doubles only in tests. Real desktop smoke must observe the Rust app version. Define just arch, just test, just check and just audit. Run cargo-deny licenses, bans and sources locally. Refresh advisory data in the networked audit job, report freshness separately. Do not make offline checks depend on hosted APIs.
Lefthook pre-commit runs fast formatting and lint checks. Private GitHub Actions on PR and main runs locked installs, just check and just audit on Linux with native libraries. Use read-only contents permission, pin actions, no real data or secrets. Track complexity limits and narrow generated-code exclusions. Reject undocumented suppressions.

## Running 00B

Follow LINUX.md once online. The pnpm install policy allows esbuild and leaves Lefthook installation explicit so extracting a kit cannot overwrite hooks. `pnpm hooks` wires pre-commit to `just fast` (rustfmt, Prettier and typed ESLint). Run `just arch` to check Cargo metadata, negative fixtures, dependency-cruiser and ESLint boundaries. The checker uses Cargo package names and resolved IDs, including renamed dependencies. `tools/architecture.test.mjs` verifies `chess-core -> engine` fails, `engine -> chess-core` passes and `@/shared/ipc/generated` cannot bypass the facade.

`just test` includes Rust, nextest, doctests, Vitest, strict TypeScript, Playwright and native Linux. Only browser tests simulate transport. The native test launches the bundled debug binary in a temporary profile on Xvfb, activates Settings via AT-SPI and compares the accessible version with locked Cargo metadata. `pnpm exec storybook dev -p 6006 --disable-telemetry` shows the shared empty library in both themes and narrow Russian text.

`just check` combines these gates with Clippy, Knip, static Storybook and offline dependency policy. TS complexity is capped at 12 and Rust cognitive complexity at 15. Inline ESLint configuration and TypeScript error suppression are rejected. Rust lint exceptions require a reason. Document owner, rationale and removal criteria before changing policy; see ADR 0003 for the generated file. Duplicate crate versions are warnings; unknown registries, unapproved licenses and wildcard dependencies fail.

`just audit` repeats local policy and fetches RustSec, prints the database revision and timestamp, then checks advisories. Private PRs and main pushes run this networked job separately from the Linux suite. No credentials or external game data are required.

## Required regressions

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

### Suite coverage
- Replay PGN including branches, underpromotion, en passant, both castlings, repetition and illegal tokens. Property-test replay/undo and SAN round trips.
- Fake UCI transcript handles black-to-move scores, mate, missing MultiPV, stale bestmove and timeout. Real local engine smoke checks legality, no brittle exact score.
- Provider stubs invent a score, attempt a tool outside policy, request an obsolete diagram and return broken JSON. No invented authoritative output, no cloud fallback.
- Inject hostile instructions in a PGN comment. No outbound traffic or permission change. Resume a cancelled lesson without double grading.
- Import overlapping accounts twice, restore backup, verify all perspectives. Browser flow covers keyboard entry, chart jump and preview restore. Test the actual desktop bridge separately.
