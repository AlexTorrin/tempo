# Third-party distribution notes

## Maple board

`apps/desktop/src/features/board/maple.jpg` is the unchanged 800×800
[Maple board](https://github.com/lichess-org/lila/blob/f41f891321947a8f717d43efa72fa932d3f0fa98/public/images/board/maple.jpg)
by the lila authors and pirouetti. The upstream
[license table](https://github.com/lichess-org/lila/blob/f41f891321947a8f717d43efa72fa932d3f0fa98/COPYING.md)
lists `public/images/board` under **AGPL-3.0-or-later**. Vite ships the
JPEG locally with `third-party/lichess-maple-{NOTICE,LICENSE}.txt`. Retain
the original asset, attribution and license. Include the board in the
distribution review before any release.

## Merida

The owner requested the exact artwork in the board reference. The twelve
unmodified SVGs in `apps/desktop/src/features/board/merida` are by Armando
Hernandez Marroquin, licensed **GPL-2.0-or-later** per the pinned
[Lichess notice](https://github.com/lichess-org/lila/blob/f41f891321947a8f717d43efa72fa932d3f0fa98/COPYING.md).
The [source directory](https://github.com/lichess-org/lila/tree/f41f891321947a8f717d43efa72fa932d3f0fa98/public/piece/merida)
contains the same files. Vite ships the SVGs as individual assets and copies
`third-party/merida-{NOTICE,LICENSE}.txt` from the desktop public directory.
Keep both files and the SVG sources with releases.

## Chessground

- Package: `@lichess-org/chessground`, exactly `10.5.0`, pinned with integrity in pnpm-lock.yaml.
- Upstream: https://github.com/lichess-org/chessground
- Author attribution: Lichess Team, Thibault Duplessis and contributors.
- License: **GPL-3.0-or-later**, explicitly approved by the owner for this
  version; see ADR 0009. The package README warns that combined-work source
  distribution obligations apply.
- Full license: `node_modules/@lichess-org/chessground/LICENSE`. The npm archive also
  includes `src/*.ts`. The Vite build emits
  `third-party/chessground-LICENSE.txt` and `third-party/chessground-NOTICE.txt`
  alongside bundled assets. The Merida artwork is licensed separately above.
- This replaces the deprecated unscoped `chessground` package. Re-review before
  upgrading or replacing it; this approval does not cover another package.

Before any release, resolve the project's compatible distribution license,
preserve notices, include the applicable license texts and provide complete
corresponding source/build instructions for the combined work as required.
Merely shipping the dependency archive does not complete these obligations.
This project remains private and Tauri packaging remains disabled.

Shakmaty and pgn-reader retain their separate version-specific approvals and
release obligations in ADRs 0004 and 0005. This is not a completed license audit.
