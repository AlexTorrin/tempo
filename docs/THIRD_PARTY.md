# Third-party distribution notes

## Chessground

- Package: `chessground`, exactly `9.2.1`, pinned with integrity in pnpm-lock.yaml.
- Upstream: https://github.com/lichess-org/chessground
- Author attribution: Thibault Duplessis and Chessground contributors.
- License: **GPL-3.0-or-later**, explicitly approved by the owner for this
  version; see ADR 0009. The package README warns that combined-work source
  distribution obligations apply.
- Full license: `node_modules/chessground/LICENSE`. The npm archive also
  includes `src/*.ts`. The Vite build emits
  `third-party/chessground-LICENSE.txt` and `third-party/chessground-NOTICE.txt`
  alongside bundled assets. No upstream piece artwork is used.
- Registry risk: the package name is marked unsupported. Re-review before
  upgrading or replacing it; this approval does not cover another package.

Before any release, resolve the project's compatible distribution license,
preserve notices, include the applicable license texts and provide complete
corresponding source/build instructions for the combined work as required.
Merely shipping the dependency archive does not complete these obligations.
This project remains private and Tauri packaging remains disabled.

Shakmaty and pgn-reader retain their separate version-specific approvals and
release obligations in ADRs 0004 and 0005. This is not a completed license audit.
