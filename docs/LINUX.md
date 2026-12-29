# Linux development

From the project root on Ubuntu 26.04 LTS (amd64), install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) and just:

```sh
sudo apt update
sudo apt install build-essential pkg-config curl wget file libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev just
sudo apt install git xvfb xauth dbus-x11 at-spi2-core python3-gi gir1.2-atspi-2.0
```

Install [rustup](https://rustup.rs/) and [Node](https://nodejs.org/) at `.node-version`. Use a user-managed Node prefix for npm. The Rust pin includes rustfmt and Clippy.

```sh
npm install -g pnpm@12.31.0
pnpm install --frozen-lockfile
pnpm exec playwright install --with-deps chromium --only-shell
cargo install --locked cargo-nextest@0.9.154 cargo-deny@0.22.3
cargo fetch --locked
pnpm hooks # in a Git checkout
just check
just dev
```

Use a graphical session. Games opens empty. Tab to the vertical divider and use arrow keys to resize; reopen to check the width. Below 721 px navigation moves above content. Toggle the theme and open Settings: expect `0.1.0` and `linux`. To exercise recovery run `pnpm exec vitest run -t rejected` (test-only IPC rejection followed by Enter on Retry). A standalone Vite browser has no native bridge.

## Resolved matrix

| Source | Versions |
|---|---|
| Ubuntu | GTK 3.24.52, WebKitGTK 4.1 API 2.52.6, librsvg 2.61.3, just 1.45.0 |
| [Rust stable](https://static.rust-lang.org/dist/channel-rust-stable.toml), [crates.io](https://crates.io/) | Rust 1.101.0, Tauri 2.13.1, tauri-build 2.8.1, serde 1.0.230, ts-rs 12.0.1 |
| [npm](https://www.npmjs.com/), [pnpm](https://pnpm.io/installation) | Node 24.22.3, pnpm 12.31.0, Tauri CLI 2.13.1 / API 2.13.0 |
| UI | React / DOM 19.3.1, Vite 8.4.6, Tailwind 4.3.5, Lucide 1.96.0, react-resizable-panels 4.28.1 |
| Checks | TypeScript 6.0.3 (typescript-eslint 8.77.0 requires <6.1), ESLint 10.17.0, Prettier 3.10.3, Vitest 5.1.2, Testing Library React 16.3.3 |
| Gates | nextest 0.9.154, cargo-deny 0.22.3, proptest 1.12.0, Knip 6.59.0, dependency-cruiser 18.9.1, boundaries 7.4.5, Storybook 11.1.0, Playwright 1.66.1, Lefthook 2.3.3 |

Upgrade one family at a time. Review upstream release notes and peer ranges, update pins and this matrix, run `cargo update -p NAME` or `pnpm update NAME`, and review both lockfiles. Regenerate intentional IPC changes with `just bindings`. Repeat `just check`, `pnpm build` and the desktop demo before committing.
