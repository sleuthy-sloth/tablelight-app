# GM app — Tauri shell pending

The GM console is a Tauri v2 app: this Vite/React frontend plus a Rust
process built on `crates/vtt-host`. The frontend here already renders
through the shared `@tablelight/render-core` package — the same one the
player page uses.

Generating the Tauri scaffolding is deliberately not committed yet; it is
the first Phase 1 task and wants to run on the machine that will build the
desktop bundle:

```bash
pnpm --filter gm add -D @tauri-apps/cli
pnpm --filter gm tauri init   # app name: tablelight · dev URL: http://localhost:1420
```

Then:

1. Add the generated `apps/gm/src-tauri` crate to the Cargo workspace
   (`Cargo.toml` members) and give it a path dependency on `crates/vtt-host`.
2. Wire tauri-specta so every command/event lands as generated TS in
   `packages/protocol` — the protocol package is build output, never
   hand-written.
3. Keep the frontend a plain browser target. If a rendering bug only shows
   up inside the webview, you have lost debugging; it must reproduce in
   Chrome first.
