dev:
    pnpm desktop

bindings:
    TEMPO_WRITE_BINDINGS=1 cargo test --workspace bindings_match

fast:
    cargo fmt --all -- --check
    pnpm format:check
    pnpm exec eslint apps/desktop/src apps/desktop/tests stories .storybook "*.ts" --max-warnings 0

arch:
    node tools/architecture.mjs
    node --test tools/architecture.test.mjs
    pnpm graph
    pnpm exec eslint apps/desktop/src --max-warnings 0

test:
    env -u TEMPO_WRITE_BINDINGS cargo test --workspace --locked
    env -u TEMPO_WRITE_BINDINGS cargo nextest run --workspace --locked
    cargo test --workspace --doc --locked
    pnpm exec vitest run
    pnpm build
    pnpm exec playwright test
    cargo build --locked -p desktop --features custom-protocol
    timeout 90 xvfb-run -a dbus-run-session -- /usr/bin/python3 tools/smoke.py

policy:
    cargo deny --frozen check licenses bans sources

audit: policy
    cargo deny --locked fetch db
    git -C "${CARGO_HOME:-$HOME/.cargo}"/advisory-dbs/advisory-db-* log -1 --format="RustSec database: %H %cI"
    cargo deny --locked check advisories

check: fast arch
    cargo clippy --workspace --all-targets --locked -- -D warnings
    pnpm exec knip
    pnpm stories
    just test
    just policy
