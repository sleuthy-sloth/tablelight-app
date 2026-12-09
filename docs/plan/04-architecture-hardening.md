# 04 — Architecture Hardening

These are the decisions that are cheap to change now and expensive after an alpha has written files to people's disks. Each has a recommended answer. The full list of open decisions is in `11-risks-decisions.md`.

## H1. Stable actor and scene identity

**Problem**: identity is a slug of a display name (`03-defects.md` D4).

**Decision**: every definition carries a required `id:` in frontmatter, unique within the vault. The filename is not identity. The journal stores ids only.

**Why now**: the journal is the one artefact that cannot be rewritten by a later migration without rewriting history. Every token event records the id it was given on the day it was placed.

**Shape**:

```yaml
---
type: actor
id: grimm-wedge        # stable; never derived from name
name: Grimm Wedge      # display only; free to change
---
```

**Cost**: the example vault and the two actors and one scene gain an `id:` line. Trivial.

## H2. Move the harness's responsibilities into `vtt-host`

**Problem**: `vtt-dev` owns vault walking, journal discovery, scene resolution, actor indexing and path safety. It is labelled temporary and it is the only code that does these jobs.

**Decision**: `vtt-host` gains, in this order:

1. `Vault::open(root)` and `Vault::scan()`: returns a deterministic index (sorted) of definitions by id and path, with per-file errors kept rather than dropped.
2. `Vault::resolve(rel)`: the path guard, moved from `vtt-dev`'s `resolve_safe`, with its tests.
3. `Campaign::journal_path()`: the one rule for which journal file is live (D-3).
4. `Session` (the writer from H3): holds the journal and the state.

`vtt-dev` shrinks to routing. Every route calls into `vtt-host`. The Tauri shell will call the same functions through IPC. Nothing is duplicated.

**Test**: the existing `vtt-dev` tests move with their functions into `vtt-host`. Route tests remain in `vtt-dev` and use `tower::ServiceExt` so they run without a socket.

## H3. A single-writer session with snapshots and compaction

**Problem**: every write replays the whole journal; every poll replays it again; concurrent writes can duplicate sequence numbers (D1); snapshots exist but are unused (`03-defects.md` D3 says they are not atomic either).

**Decision**:

- One `Session` owns the journal file handle and the current `State` for the process lifetime. All writes go through it. A mutex or a task queue gives the ordering.
- On open: load the newest valid snapshot (atomic write, D3), then replay only the lines after its seq. A snapshot is valid if its seq exists in the log and the state hash recorded in it matches a recomputation.
- Snapshot every N events (start at 500) or on scene change, written atomically, never deleting the log.
- The log is never rewritten, except the recovery of a torn tail (D2), which keeps a backup.
- Reads (`/api/state`) serve the in-memory state; the poll no longer replays from disk. Disk is consulted only for changes made outside the process, and that case is the watcher's job, not a poll's.

**Why**: this turns O(history) per operation into O(events since snapshot). It also removes the reason the poll exists.

**Cost**: moderate. It is the largest single change in this plan. It is also the change the design doc already calls for.

## H4. Token positions: record the decision

**Problem**: `TokenMoved` carries a `Cell`. Smooth, pixel-precise movement cannot be represented.

**Decision**: Phase 1 is grid-snap only, which matches the locked scope ("square grid only; grid-snap token drag"). Record that in an ADR. If free movement is ever needed, add a new event variant (`TokenMovedFree`) rather than changing `TokenMoved`, because changing an existing variant breaks every journal written before the change.

**Why**: the event enum is serialised to disk. Additive variants are safe; changed variants are migrations. Writing this down now keeps a future contributor from "fixing" it in place.

## H5. No floats in the state that gets hashed

**Problem**: `state_hash` hashes `serde_json` output of `State`. Determinism across native and wasm depends on nothing in `State` being a float, because float formatting and fused operations can differ. Today it holds by accident: every field is an integer or a string.

**Decision**:

- Keep `State` integer and string only. Use fixed-point (millimetres, milli-units, or basis points) for anything continuous. Consistent with the architecture's "units are integers" rule elsewhere.
- Enforce it with a test that serialises a populated `State` and asserts no `.` or `e` appears in numeric positions. A simpler and stronger version: a unit test that a `State` with every field populated round-trips and hashes identically on a second build.
- Visibility (`f32`) stays outside `State`. It is GM-computed, derived, and transmitted as polygons.

## H6. Enforce the schema version

**Decision**: `schema:` read on every definition. Unsupported values rejected with the file name. Missing values default to 1 with a warning. A migration table is created empty now so the mechanism exists before it is needed. See D12.

## H7. The player data path filters, it does not dim

**Decision, stated as a rule**: hidden tokens, unrevealed fog, GM-only pins and GM notes never reach the player page's data. They are removed before the renderer receives them. Opacity and CSS are presentation, not security. The player page must be built so that a DevTools inspection of its state shows no hidden token. This is a Phase 1 requirement because the TV view is a player view.

**Test**: a player-role snapshot of state contains no entry whose `hidden` is true, and the fog polygon list is the same as the GM's only where the player can see.

## H8. Keep the wasm seam honest without building wasm yet

**Problem**: the wasm claim is the foundation of Phase 2 and is currently unverified (`02-claim-vs-reality.md` row 1).

**Decision**: do not build wasm in Phase 1. Do add a native, checked-in test that the core is buildable with the flags a wasm target needs (no `std::time`, no `std::fs`, no threads in `vtt-core`). A `cargo check --target wasm32-unknown-unknown` job is the cheapest way to catch a violation. The target needs installing in CI; that is a one-line change, and I flag it under D-4 because it adds a toolchain target.

**Why**: Phase 1 is one local screen. Wasm only matters when players run the core. Building it now spends weeks on a path no user reaches yet.

## H9. Typed boundary between host and UI

**Decision**: the names and shapes of commands and events the GM console receives are defined once, in Rust, and exported. Until Tauri lands, the HTTP routes are the boundary and their JSON shapes are the contract; a test asserts each route's response matches a serde type. When Tauri lands, `tauri-specta` takes over. Do not write the TypeScript types by hand; `packages/protocol` must stay generated.

## H10. Crate boundaries that must not move

- `vtt-core`: no IO, no clock, no threads, no filesystem. Enforced by review and by the wasm check in H8.
- `vtt-host`: owns the filesystem and the journal. No sockets.
- `vtt-signal`: owns sockets. No state beyond live connections.
- `vtt-dev`: routing only, after H2. It may be deleted when the shell lands.
- `render-core`: browser-pure. Imports nothing from the apps.

Write these into `docs/ARCHITECTURE.md` as rules, not as a description of the current state.
