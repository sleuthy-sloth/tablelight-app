# 02 — Claim vs Reality

Each row takes one promise from `README.md` or `docs/ARCHITECTURE.md` and checks it against the source. Status key:

- **Implemented**: code exists and a test covers the behaviour.
- **Partial**: some of the promise exists; the rest is missing or unwired.
- **Absent**: no code path reaches it.
- **Contradicted**: the code does the opposite of what is promised.

Evidence is file and function. "Static" means it was checked by reading, not running.

## Core promises

| # | Promise (source) | Status | Evidence |
|---|---|---|---|
| 1 | One pure `apply(state, event)` runs on the GM (native), players (wasm) and in tests (ARCH §0.3) | Partial | Native and tests: yes. Wasm: no `cdylib` crate type, no wasm target, no wasm build in CI, no player code loads it. `apps/player/src/main.ts` never touches the core. |
| 2 | Divergent peers are caught by a blake3 state-hash compare every 10 s (ARCH §6.1) | Partial | `state_hash` exists and is unit-tested. Nothing compares hashes between peers, because there are no peers. `/api/event` returns the hash; the GM app reads only `seq`. |
| 3 | Files are the source of truth for definitions; the journal for session state (ARCH §2) | Implemented | `parse_definition` reads files; `replay` reads the journal; the GM app composes both. Static. |
| 4 | Editing an NPC's AC in Obsidian lands in about 300 ms (ARCH §2) | **Contradicted** for the running app | `vtt-dev` does not construct a `VaultWatcher` at all. `apps/gm/src/App.tsx` fetches `/api/actors` once at load and never again. An AC edit is invisible until reload. |
| 5 | Watcher: debounce 300 ms, content-hash no-op filter, one batch per burst (ARCH §2) | Partial | Debounce and hash filter implemented and tested (`watcher.rs`). No consumer in the running app. Deletions produce nothing. Startup produces nothing for existing files (no initial scan). |
| 6 | Parse errors read like a compiler (ARCH §2, README) | Partial | Parser errors name the file and the fault (`vault.rs`, tested). The watcher discards them (`Err(_) => {}` in `process_path`). `vtt-dev` returns them as 422 bodies, which is the only place a user sees them. |
| 7 | Append-only journal with replay, snapshots and corrupt-log detection (ARCH §3) | Partial | Append, replay, seq-gap and corrupt-line detection implemented and tested. Snapshots are written and loaded only by tests; `Journal::open` always replays from line 1. |
| 8 | Event log is the save file, undo and replay harness (ARCH §0.1) | Partial | Save and replay: yes. Undo: no function, no inverse events. "Rewind to seq N" is described; not built. |
| 9 | Validate before write: an event any peer would reject never reaches disk (ARCH §3) | Implemented | `Journal::append` applies first; test `invalid_events_write_nothing` checks file length. |
| 10 | Seeded authoritative rolls: the host draws the seed (README, ARCH §0.3) | Partial | `roll_dice(seed)` is deterministic and tested. The seed is supplied by whoever posts the event; `/api/event` accepts any seed from any caller. The host draws nothing. |
| 11 | Dice grammar and roller with a roll log (ARCH §7 Phase 1 must-have) | Partial | Roller and `Roll` log in state exist. No expression grammar (`1d20+5`, advantage). No UI shows the log. |
| 12 | Soft dynamic lighting with radial shadow maps at 60 FPS (ARCH §4) | Absent | No shadow map, no FBO, no light pass in `render-core`. `render-core` header says so: "next". |
| 13 | Walls and LOS lighting, the differentiator (ARCH §5 Phase 1) | Partial | CPU visibility polygons exist and are tested (`visibility.rs`). Not rendered as light; used only as fog polygons. Attached lights skipped. |
| 14 | Doors: closed doors block, open doors pass, windows pass (ARCH §2, defs) | **Contradicted** | `WallKind` and `closed` are parsed and never read by `visibility.rs`. Every wall blocks; a window blocks light; an open door blocks light. |
| 15 | Persistent explored fog, `fog.mode: explored` with a mask (ARCH §4) | Absent | `FogMode::Explored` passes validation and the renderer draws it exactly like `revealed`. Nothing generates the mask. Silently misrepresents the scene. |
| 16 | Fog of war with visibility from walls and torch (README demo) | Implemented (demo) | `/api/visibility` returns polygons; `fogMesh` punches them out of a Canvas2D darkness layer. Static. |
| 17 | Content-addressed assets: blake3 id, WebP pyramid at import (ARCH §3) | Partial | Hash computed in the watcher. No WebP encoder, no pyramid, no import pipeline. `tools/gen-example-assets.py` generates demo art, not the pipeline. |
| 18 | Two DataChannels, 16 KiB chunks, backpressure at 4 MB/1 MB (ARCH §3) | Absent | Documented as a comment in `packages/net`. `connect()` throws. |
| 19 | WebRTC P2P: a remote player joins by link (Phase 2 exit) | Absent | `packages/net/src/index.ts` throws "not wired yet". |
| 20 | Signalling: six-character codes, zero persistence (ARCH §3) | Implemented | `vtt-signal/src/main.rs`; tested; nothing written to disk. |
| 21 | Signalling safety limits (implied by "a $4 VPS") | Absent | No peer cap, idle timeout, message size limit, or rate limit. |
| 22 | Typed IPC via tauri-specta (ARCH §1) | Absent | No `src-tauri` directory. `packages/protocol` contains a README only. |
| 23 | Tauri v2 desktop shell (README, roadmap) | Absent | No Tauri project anywhere in the tree. |
| 24 | Player page under 150 KB gzipped (ARCH §1) | Absent | Player page renders an empty scene. Size unmeasured. |
| 25 | Player view never receives hidden tokens (README, ARCH §7) | Absent | Player page has no data path. When it is built, hidden tokens must be filtered in the data layer. Current `render-core` only dims them to 35%, which is a GM-side rule. |
| 26 | Hidden tokens render at 35% for the GM (ARCH §7 locked decision) | Implemented | `render-core` sets opacity 0.35 for `hidden`. Static. |
| 27 | Token drag writes an authoritative `TokenMoved`, ack carries the hash (README) | Implemented | `App.tsx` `onTokenDrop` posts; `api_event` returns `{seq, hash}`. Rollback on rejection implemented. |
| 28 | Drop snaps to a cell (ARCH §4, Phase 1) | Partial | Snaps, but a token larger than medium lands one cell off on any drag. See D9 in `03-defects.md`. |
| 29 | Grid is shader-drawn, zero geometry (ARCH §4) | Implemented | `GRID_FRAG` uses `fwidth`. Static. Grid uniforms can go stale (D8). |
| 30 | Cursor-anchored zoom and pan (ARCH §4) | Implemented | `wheel` handler anchors at cursor. Static. |
| 31 | Token layer uses atlas and instancing past about 150 tokens (ARCH §4) | Absent | Deferred by the doc itself. One mesh per token. Fine for now. |
| 32 | Event log and snapshots from day one, so Phase 2 is "broadcast what you have" (ARCH §5) | Partial | Log yes. Snapshots not used. See row 7. |
| 33 | Hex grids additive, cell coordinates abstract (ARCH §5) | Implemented (data), Absent (render) | `Cell` is an abstract pair; `GridType` includes hex variants; renderer draws square only. |
| 34 | Ruleset as data: `dnd5e-2024.yaml`, opaque `system` block (ARCH §2) | Partial | YAML file exists. Nothing parses it. `system` stored as `serde_json::Value`. `dice` formulas (`@abilities.DEX.mod`) have no evaluator. |
| 35 | `schema: 1` in every file, versioned (ARCH §2) | **Contradicted** | `SCHEMA_VERSION = 1` exists in `defs.rs` and is never read. The `schema` key in every example file is ignored. |
| 36 | `vtt doctor` reports like a compiler (README, ARCH §6) | Absent | No `doctor` command. |
| 37 | Obsidian edits mid-session cannot corrupt positions (README rule 3) | Implemented in principle | Definitions and events are separate stores. But a renamed actor orphans tokens (identity, D4). |
| 38 | Actor identity matches the vault filename (`vtt-core` doc) | **Contradicted** | `ActorId` is a slug of the `name:` field, not the filename. Renaming `name:` in Obsidian changes the id. |
| 39 | Demo: 70 px grid, two tokens, one hidden, torch fog, drag writes journal (README) | Implemented | Static reading: scene file, journal and renderer agree. Not run. |
| 40 | `git restore` the session file resets the demo (README) | Implemented | `session.ndjson` is tracked (blob present in tree). |
| 41 | CI runs `cargo test` and `pnpm -r typecheck` and `build` on push and PR (repo) | Implemented, unverified | `ci.yml` present. I could not see a run result in this session. |
| 42 | Node 22+ (README); CI uses Node 24 | Consistent | Node 24 satisfies `>=22`. |
| 43 | Architecture doc is the design of record (README) | Partial | Good and specific. Several numbers are unverified estimates presented as facts (see `09-performance.md`). |

## Summary of contradictions

Five rows are contradicted: 4 (live AC edits), 14 (door and window semantics), 35 (schema version), 38 (actor identity), and the `fog.mode: explored` silent fallback under row 15. Every one of them is in the core product path, not a edge. Each is cheap to fix now. Each becomes a migration after an alpha ships files people have already written.

## What the README overclaims, plainly

- "Players open a URL": no player path exists.
- "Edits hot-reload": the watcher is correct and disconnected.
- "Dynamic lighting and soft fog at 60 FPS": neither exists; the fog that exists is hard-edged and at current visibility only.
- "Status: pre-alpha": accurate. Keep it.
