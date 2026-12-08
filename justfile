default: check

check:
    cargo check --workspace
    pnpm -r typecheck

test:
    cargo test --workspace

build:
    pnpm -r build

dev-player:
    pnpm --filter player dev

dev-gm:
    pnpm --filter gm dev

signal:
    cargo run -p vtt-signal
