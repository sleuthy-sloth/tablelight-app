# 01 — Current State Audit

Verification method: every file below was read from `raw.githubusercontent.com` at tree `6857a2d` on `main`. Sizes are blob sizes from the GitHub tree API. Test counts are occurrences of `#[test]` in the files read. No code was executed — no shell, no `cargo`, no `pnpm`. Statements about runtime behaviour are static reading and are labelled where they depend on an inference rather than an assertion in a test.

## Repository shape

```
gridloom/
├── .github/workflows/ci.yml      635 B   2 jobs: cargo test, pnpm typecheck+build
├── crates/
│   ├── vtt-core/                27.5 KB  pure domain → native + wasm
│   ├── vtt-host/                29.3 KB  vault IO, watcher, journal
│   ├── vtt-signal/               5.0 KB  WebRTC signalling relay
│   └── vtt-dev/                 13.7 KB  dev HTTP harness (temporary by its own doc)
├── apps/
│   ├── gm/                       5.4 KB source  React console, demo-scene hardcoded
│   └── player/                   0.4 KB source  stub; renders nothing
├── packages/
│   ├── render-core/             16.7 KB  Three.js renderer (largest TS file)
│   ├── net/                      1.3 KB  interface only; `connect` throws
│   ├── protocol/                 0.3 KB  README only, no generated types
│   └── rulesets/                 1.4 KB  dnd5e-2024.yaml, 732 B, declarative only
├── examples/yarrow-hollow/               demo vault: 1 scene, 2 actors, 2 assets, 5 events
├── docs/ARCHITECTURE.md         18.7 KB  the design document
└── justfile, Cargo.toml, package.json, pnpm-workspace.yaml, tsconfig.base.json
```

Absent from the tree entirely: any `src-tauri`, any `tests/` directory at any level, any benchmark, any `benches/`, any JSON Schema export, any `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml` or `.editorconfig`, any `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md`, issue or PR templates, and any documentation other than `ARCHITECTURE.md` and the README.

## Crate by crate

### `crates/vtt-core` — 27.5 KB, 15 tests

`lib.rs` (9.9 KB): `State`, `Event`, `Token`, `Roll`, `apply`, `roll_dice`, `state_hash`. Six event variants: `SceneOpened`, `TokenPlaced`, `TokenMoved`, `TokenRemoved`, `TokenVisibility`, `DiceRolled`. Four `ApplyError` variants.

| Works | Notes |
|---|---|
| `apply` purity | No IO, no clock, `BTreeMap` throughout. Holds. |
| `roll_dice` | blake3 counter mode, rejection-sampled, tested for determinism, range, and seed sensitivity. |
| `state_hash` | blake3 over `serde_json::to_vec(state)`. Correct today because every field is an integer or a string. |
| Error semantics | Every error path returns before mutation. Verified by reading each arm; not covered by a dedicated test. |

Gaps: no HP/damage/conditions event; `TokenMoved` carries integer `Cell` only; `state_hash` re-serialises the unbounded `rolls` vector; no `DiceRolled` expression grammar (only `sides`/`count`/`modifier`); no `ActorId` resolution (the type is a `String` with a doc comment claiming it matches a filename, but nothing enforces or derives it).

`defs.rs` (9.4 KB): `Scene`, `Actor`, `Grid`, `Wall`, `Light`, `Fog`, `Pin`, `Audio`, `TokenSize`, `VisionMode`, `WallKind`, `FogMode`, `GridType`, plus `validate()` on `Scene` and `Actor`. 3 tests.

| Works | Notes |
|---|---|
| Structural validation | Duplicate light ids, degenerate walls, zero cell size, explored fog without a mask, intensity range. All tested. |
| Opaque `system` | Stored as `serde_json::Value` so core needs no YAML dependency. Correct call. |
| Kebab-case enums | Round-trip tested. |

Gaps: `SCHEMA_VERSION = 1` exists and is **never checked anywhere** — the `schema: 1` key in every example file is inert. `Grid.origin` is `(u32, u32)` so negative origins are unrepresentable. `Actor` has no id field. `Definition` derives `Serialize` but not `Deserialize`, so it can travel one way only.

`visibility.rs` (8.3 KB, 5 tests): angular sweep over wall endpoints, three probe angles per endpoint, `ray_segment` intersection, radius clamp, per-light FOV assembly. Tests cover an unobstructed field, a closed room reaching all four corners, light escaping through a doorway, radius clamping, and the grid-scale conversion.

Two documented limitations that matter more than they look: `scene_light_fov` skips lights with an `attached` wikilink ("their position comes from live token state, not the file"), which is the *most common* case — a torch a PC carries. And `WallKind`/`closed` are parsed and then ignored: the sweep treats every wall, door and window identically as an opaque segment.

### `crates/vtt-host` — 29.3 KB, 17 tests

`vault.rs` (7.3 KB, 4 tests): frontmatter splitting (BOM strip, CRLF, `---` on its own line), `parse_definition` with `type:` sniffing, `parse_scene`, `parse_actor`. Errors name the file and the fault.

`journal.rs` (8.7 KB, 5 tests): `Envelope { seq, ts, author, event }`, `Journal::open` / `append` / `sync`, `replay`, `write_snapshot`, `load_snapshot`.

`watcher.rs` (8.0 KB, 3 tests): `notify-debouncer-full` at 300 ms, `process_path` split out for testability, content-hash cache, `VaultEvent::DefinitionUpdated` / `AssetChanged`.

`lib.rs` (4.4 KB, 5 tests): `PathClass` and `classify` with a careful ordering rule (`.vtt` before the generic dot rule; `derived` only under `assets/`).

`error.rs` (0.8 KB): `HostError`, including `CorruptJournal { seq, why }`.

Gaps that block a real application:

- **No vault scanner.** Nothing walks the folder and produces a definition index. `replay` reads a journal; nothing reads a vault. The watcher's cache starts empty and only reports *changes*, so on startup it emits nothing for files that already exist. `vtt-host` can produce deltas and cannot produce a snapshot.
- **Snapshots are dead code.** `write_snapshot` and `load_snapshot` are exported and unit-tested, and no caller exists. `Journal::open` always replays from line 1. There is no compaction, no snapshot-on-boundary, and no "load latest snapshot then replay from its seq".
- **Journal rotation is unmodelled.** `find_journal` in the harness picks one file; `Journal` takes one path. If sessions rotate, sequence numbers must be global across files or replay breaks, and nothing says which.
- **A torn final line is unrecoverable.** `corrupt_journals_are_detected` asserts `Journal::open` on a torn file returns `Err`. The library deliberately refuses to open the log rather than truncating the unacknowledged tail.
- **Parse errors are swallowed.** `process_path` does `Err(_) => {}`. The architecture promises compiler-style diagnostics; today they vanish with no channel to the UI.
- **No deletion or rename events.** Deleting a scene or actor in Obsidian produces nothing, because `fs::read_to_string` fails and the function returns early.

### `crates/vtt-signal` — 5.0 KB, 2 tests

Six-character room codes over an unambiguous alphabet (no `0/O/1/I/L`) with uppercasing and a validity test; per-peer `mpsc` outbound queue; room registry in `Arc<Mutex<HashMap>>`; empty rooms removed on last disconnect; nothing written to disk.

Gaps: no peer cap per room, no idle timeout, no ping/pong keepalive, no message size limit, no rate limit, no logging or metrics, and no authentication of any kind — a six-character code is the only credential, which is acceptable for an SDP relay but should be a stated decision rather than an omission.

### `crates/vtt-dev` — 13.7 KB, 5 tests

The largest Rust file in the repository. Seven routes: `/health`, `/vault/{*path}`, `/api/definition`, `/api/actors`, `/api/state`, `/api/event`, `/api/visibility`. Contains `resolve_safe` (path guard), `mime_for`, `slugify`, `collect_markdown`, `find_journal`, `find_scene`.

This crate contains the four functions a real host needs and does not have. See `04-architecture-hardening.md` H2.

### `packages/render-core` — 16.7 KB

`SceneStore` (framework-agnostic view state with a listener set), `createTabletop` returning handles. Layers implemented: 0 map quad, 1 shader-drawn grid (`fwidth`-based, GLSL3, `discard` when off), 2 tokens (individual meshes), 2.5 fog (Canvas2D rasterised to a `CanvasTexture`, `destination-out` punches for polygons). Cursor-anchored wheel zoom clamped to `[0.05, 12]`, pan with pointer capture, token hit-test and snap-to-cell on drop. `ResizeObserver`-driven resize. Full `dispose`.

Gaps: no wall layer, no lighting layer, no drawing layer, no explored mask, no context-loss handler, no `MAX_TEXTURE_SIZE` probe, no render-on-dirty (the animation loop runs at display rate unconditionally), no equality check in `SceneStore` so every `set` forces a full rebuild including a full-resolution fog re-raster, and grid uniform updates that are only reachable through `rebuildMapLayers` (see `03-defects.md` D8).

### `apps/gm` — 6.3 KB, `apps/player` — 1.7 KB

GM: React, one effect, `fetch` against the dev server, `Scenes/Yarrow Hollow.md` hardcoded, a 2.5 s poll for state only, optimistic token drop with rollback on rejection. Actors fetched once and never refreshed.

Player: nine lines of code. Creates a `Tabletop` against an empty `SceneStore`, so it renders a dark plane with no scene. It does not view a scene, does not connect, and has no wasm core.

## Test inventory

39 unit tests, 0 integration tests, 0 property tests, 0 benchmarks, 0 wasm-parity tests, 0 renderer tests.

39 tests | distribution: core 15, host 17, signal 2, dev 5

The tests that exist are good, and the gap is not quality — it is *kind*. There is no test asserting that a randomly generated event sequence produces the same `state_hash` under two independent interpreters, which is the single claim the entire sync design rests on. The architecture document calls for exactly that test ("random event sequences must produce identical state hashes in native and wasm builds"). It is not written.

## Summary judgement

A well-disciplined core with a high-quality test style, wearing a product that is about a third built. The gap is not talent or care; it is that the design surface grew faster than the implementation, and that a temporary harness absorbed the responsibilities of the real host. Both are cheap to correct now.
