# 03 — Defects

Severity:

- **P0**: can lose or brick a campaign's data. Fix before any external user touches the app.
- **P1**: wrong behaviour a GM will notice, or a broken promise in the core product. Fix in Phase 1.
- **P2**: latent, cosmetic, or dev-only. Fix when touched, or before the surface it sits on is shipped.

All were found by reading source at tree `6857a2d`. None were reproduced by running code, because this environment has no shell. Each entry names the test that should exist when it is fixed.

## P0 — data safety

### D1. Duplicate sequence numbers under concurrent writes

- **Where**: `crates/vtt-dev/src/main.rs`, `api_event`.
- **Mechanism**: every request calls `Journal::open(path)`, which replays the file and sets `next_seq` from the replayed state. Then `append` writes `next_seq`. Nothing serialises requests. Two concurrent POSTs can both replay `seq = N-1`, both pick `seq = N`, and both append. Axum runs handlers concurrently on a multi-threaded runtime, so this can happen when two events arrive close together, for example a token drag and a dice roll.
- **Consequence**: the next `replay` sees a line whose seq does not match the expected value and returns `CorruptJournal`. `Journal::open` refuses to open the file. The campaign is unopenable by the app until someone edits the NDJSON by hand.
- **Fix**: one writer owns the journal for the process lifetime (a task with an mpsc queue, or a `Mutex<Journal>` held across the apply and append). Sequence is assigned inside the lock. Under the Tauri shell this becomes the single writer for all IPC.
- **Test**: spawn N concurrent appends against one journal, then `replay` and assert contiguous seqs and equal hashes. A loom or ordinary threaded stress test is enough.

### D2. A torn final line bricks the journal

- **Where**: `crates/vtt-host/src/journal.rs`, `append` (write then flush, no fsync), `replay` (strict).
- **Mechanism**: a crash or power cut mid-`write_all` leaves a partial JSON line at the end. `replay` fails on that line. `Journal::open` refuses the file. The existing test `corrupt_journals_are_detected` asserts this refusal as the intended behaviour.
- **Consequence**: one half-written event, which was never acknowledged to anyone, makes the whole campaign unopenable. For a local-first app with no server copy, that is the worst failure mode available.
- **Latent sub-bug**: if the torn tail has no trailing newline, a later `append` on a repaired-but-not-truncated file would concatenate onto the partial line. Today this cannot happen because `open` refuses. Any fix must truncate, not append past it.
- **Fix**: on open, if the **last** line alone fails to parse and the file does not end in a newline, copy the file to `session.ndjson.recovered-<ts>` then truncate to the last good newline, and report the recovery to the UI. A bad line anywhere else still refuses, as now. Acknowledge an event only after `sync_data()`, which the harness already does; make `append` do the same for the library path.
- **Test**: write N good lines then a torn fragment; open; assert N events applied, a backup exists, and a subsequent append produces a clean file. Keep the existing mid-file corruption test.

### D3. Snapshot writes are not atomic

- **Where**: `journal.rs`, `write_snapshot` uses `std::fs::write`.
- **Mechanism**: truncate then write. A crash between leaves an empty or partial file.
- **Consequence**: currently unused, so no user impact. Becomes P0 the moment replay starts preferring snapshots (see H3).
- **Fix**: write to a temp file in the same directory, `sync_data`, `rename` over the target.
- **Test**: kill-at-midpoint is hard; at minimum assert no reader ever sees a path that is partial, by checking the temp-then-rename sequence.

### D4. Identity is a slug of a display name

- **Where**: `vtt-dev` `slugify`, `api_actors`; `vtt-core` `ActorId` doc comment.
- **Mechanism**: actor id = `slugify(actor.name)`. Renaming `name:` in Obsidian (a normal edit) changes the id. Every historical `token_placed` for that actor now refers to a missing actor. Two actors with the same name in `Actors/PCs` and `Actors/NPCs` collide; `api_actors` silently overwrites the earlier one.
- **Consequence**: tokens render with an empty image URL (`tokensFromState` falls back to `{}`), and the journal still validates because `TokenPlaced` does not check the actor exists. Silent wrong state.
- **Fix**: explicit `id:` in frontmatter, required, unique within the vault, validated; the filename is the default only when `id:` is absent and is a warning, not silent. The journal stores the id. Migration: one-time rewrite of the example vault and a test that renaming `name:` leaves the id.
- **Test**: rename a display name; assert tokens still resolve. Duplicate ids: assert a vault-level error naming both files.
- **Decision required**: see D-2 in `11-risks-decisions.md`.

## P1 — wrong behaviour in the product path

### D5. The vault is never scanned at startup

- **Where**: `vtt-host` (no scanner), `vtt-dev` (`collect_markdown` per request).
- **Mechanism**: the watcher's cache starts empty and emits only changes. Nothing builds an index of the vault. `find_scene` without `?path=` takes the first file from `read_dir`, whose order is not defined.
- **Consequence**: the app has no notion of "the campaign". The scene picked can differ between machines.
- **Fix**: `vtt-host::Vault::scan(root)` returns an index of definitions by id and path; sorted deterministically; `Campaign.md` names the default scene. Covered in `04-architecture-hardening.md` H2.

### D6. Watcher discards parse errors and deletions

- **Where**: `watcher.rs`, `process_path`: `Err(_) => {}` for parse failures, and an early return when `read_to_string` fails (which is what a deleted file does).
- **Consequence**: a half-typed frontmatter block in Obsidian produces no feedback. Deleting a scene or actor produces nothing; the GM app keeps showing it.
- **Fix**: emit `VaultEvent::DefinitionInvalid { path, why }` and `VaultEvent::DefinitionRemoved { path }`. Keep the cache keyed on path and remove the entry on delete.
- **Test**: write invalid frontmatter, assert the invalid event; delete, assert the removed event.

### D7. Actor AC edits never reach the GM view

- **Where**: `apps/gm/src/App.tsx` (actors fetched once), `vtt-dev` (no watcher).
- **Consequence**: the headline promise of the README ("edit in Obsidian mid-session") is not met. This is the single most likely thing a demo viewer would test.
- **Fix**: wire `VaultWatcher` into the host; on `DefinitionUpdated` for an actor, refresh the actor map and re-render tokens. Pair with D6.
- **Test**: an integration test that edits an actor file and asserts the next `/api/actors` returns the new value within the debounce window plus margin.

### D8. Grid uniforms go stale after load

- **Where**: `render-core/src/index.ts`, `rebuild()` calls `rebuildMapLayers()` only when the map width changes.
- **Mechanism**: `setGrid` after the map is loaded triggers `rebuild`, which does not re-run `rebuildMapLayers` for the same map, so `uCell`, `uOrigin` and `uGridOn` keep their old values.
- **Consequence**: latent. The GM app sets the grid before the map and never changes it, so the demo is correct. Any future grid editor, or a scene switch to a same-width map, shows the old grid.
- **Fix**: compare grid config to the last applied one in `rebuild()` and update uniforms when it differs.
- **Test**: renderer unit test with a fake WebGL context, or a headless snapshot (see `07-testing.md`).

### D9. A token larger than medium lands one cell off on drag

- **Where**: `render-core`, `tokenWorldPos` places a token's centre at `col + cells/2`; `pointerup` converts the mesh centre with `Math.floor`.
- **Mechanism**: for a 2×2 token at column `c`, its centre is at `c + 1.0` cells. Dropping without moving computes `floor(c + 1.0) = c + 1`. The token shifts one cell right and one down on every drag.
- **Consequence**: latent in the demo (tokens default to medium). Any Large creature, which is common, drifts.
- **Fix**: derive the anchor as `floor(centre - cells/2)` in cell units, or compute the cell from the top-left corner.
- **Test**: for each size, place, drop at the same position, assert the cell is unchanged.

### D10. Doors and windows do not affect light

- **Where**: `vtt-core/src/visibility.rs`, `scene_light_fov` passes every wall as a plain segment.
- **Consequence**: the doc's own example (a closed door blocks, an open door passes) cannot work. A window blocks. The differentiator is wrong for the most common architectural feature.
- **Fix**: filter segments by kind and `closed` before the sweep: `Wall` and closed `Door` block; open `Door` and `Window` do not. Window glass could be a separate pass later; do not block.
- **Test**: the existing doorway test, plus one with `closed: false` asserting light passes and one with `kind: window`.

### D11. `fog.mode: explored` silently renders as `revealed`

- **Where**: `render-core` draws only current visibility; `defs.rs` validates that `explored` has a mask, but nothing reads the mask.
- **Consequence**: the scene author chooses explored fog; the table sees the wrong fog and nothing says so.
- **Fix, Phase 1**: either implement the persistent mask (see `05-phase-1-worksheet.md`, wave 5) or reject `explored` at validation with a clear message until it exists. Do not render it as something else.
- **Test**: validation test; or a renderer test that `explored` produces a mask texture.

### D12. Schema version is never checked

- **Where**: `defs.rs`, `SCHEMA_VERSION`.
- **Consequence**: every file says `schema: 1`. When the format changes, old and new files parse by accident or fail with unhelpful serde messages. Files outlive the app.
- **Fix**: on parse, read `schema`; reject a value greater than supported with a message naming the file and the supported range; keep a migration registry for lower values. Missing `schema` is a warning, default 1.
- **Test**: a file with `schema: 2` is rejected with a clear message; a file with no key parses with a warning.

### D13. The client chooses the dice seed

- **Where**: `vtt-dev` accepts any `DiceRolled { seed }` from `/api/event`.
- **Consequence**: the design says the host draws the seed. Today any caller can choose a seed and therefore an outcome. Harmless in a local dev harness; wrong for anything peer-facing. Also, a `u64` seed above 2^53 loses precision in JavaScript. The GM app does not read seeds back, but P2P players would.
- **Fix**: move seed generation into the host (`vtt-host` draws from the OS RNG when it accepts a roll intent). Represent the seed as a string or split high/low in any JSON that reaches the browser.
- **Test**: a roll intent without a seed is accepted and the journal contains a host-chosen seed; a seed above 2^53 round-trips through JSON.

### D14. Positions and actors are not validated against the scene

- **Where**: `apply` (`TokenPlaced` does not check the cell or the actor).
- **Consequence**: a token off the map, or with an actor not in the vault, is accepted. It renders with a blank image or off-screen.
- **Fix**: validation at the host boundary, not in `apply` (which must stay independent of the vault). `apply` stays as is; the host checks actor existence and map bounds before append.
- **Test**: rejected with a named reason.

## P2 — latent or dev-only

### D15. Journal comments disagree with the code on fsync
- `journal.rs` says fsync happens at snapshot boundaries, not per event. `api_event` calls `sync()` after every append. The per-event fsync is the *safer* choice and the acknowledgement is only sent after it, so the durability is correct. The comment is wrong, and the policy should be decided once (see D-5 in `11-risks-decisions.md`). On SD-card homelab hardware, per-event fsync is the cost to watch.

### D16. Renderer rebuilds everything on any change
- `SceneStore.changed()` notifies on every setter, and `rebuild()` refills the full-resolution fog canvas on every token move. No equality check. This is a performance defect; see `09-performance.md`.

### D17. Hidden-token filtering is a GM-side opacity rule
- `render-core` dims hidden tokens to 35%. That is correct for the GM. It must never be the mechanism that hides tokens from players. The player data path, when built, filters by `hidden` before the renderer sees the array. Record this as a rule in `04-architecture-hardening.md` H7.

### D18. `Definition` cannot be deserialised
- `#[derive(Serialize)]` only. Fine today; blocks any test that round-trips a definition, and any cache of parsed definitions.

### D19. The dev API takes an unauthenticated author string
- `author` is any string, unchecked. The harness binds 127.0.0.1, so exposure is local. Acceptable for a dev harness; must not survive into the Tauri build, where author comes from the host.

### D20. Undefined file rotation
- `find_journal` picks the lexicographically largest `session*.ndjson`. If a second session file is ever created, seq numbering across files is undefined. Decide (D-3) before a second file exists.

### D21. Claimed visibility cost is unmeasured
- `ARCHITECTURE.md` says a 500-wall room is "well under 1 ms". `visibility.rs` says the cost is O(3·walls²) and "spatial-hash territory later". The architecture's figure is not supported by the code's own comment. See `09-performance.md`.
