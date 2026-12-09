# 09 — Performance

Nothing in this file has been measured. There is no shell in this environment, so no benchmark has run. The figures below are either budgets proposed for the project to meet, or arithmetic on the code as written. Arithmetic is labelled as such. The first benchmark run replaces every estimate here with a number, and this file should be updated when that happens.

## Budgets to adopt

| Operation | Budget | Why this number |
|---|---|---|
| Frame time, GM console, 1080p, integrated GPU | 16.7 ms (60 FPS) with 4 lights and 300 walls | The Phase 1 wave 4 target, and the minimum for a fight to feel live |
| Token drag, local | No dropped frames while dragging | The GM does this constantly |
| Token drop to journal ack | under 50 ms on the local host | Anything slower reads as lag on a TV |
| Scene open, 200-wall scene | under 500 ms to first frame | A GM does this between rooms |
| Journal open, 10,000 events | under 200 ms with a snapshot present | Only achievable with H3; without it, linear in history |
| Journal open, 10,000 events, no snapshot | reported, not budgeted | Proves the snapshot path is needed |
| Visibility, per light, 300 walls | under 2 ms | Dirty-only, but it runs on every wall edit |
| Player page, gzipped | under 150 KB | Repository target, ARCH §1; unmeasured |
| Memory, GM console, steady state | under 500 MB | Leaves room for the browser on a 8 GB laptop |

## The five hot spots, by how soon they bite

### 1. Journal replay is linear in history, on every read and every write (certain, Phase 1)

`/api/state` and `api_event` both call `Journal::open`, which replays from line 1. The GM app polls `/api/state` every 2.5 s. Each poll reads the whole file, parses every line and applies every event. The cost grows with the session, and a real session is thousands of events. This is the first performance failure a user will see, and it is an architectural cost, not a tuning problem. Fixed by H3 in `04-architecture-hardening.md`, wave 2 in `05-phase-1-worksheet.md`.

Note that the 2.5 s poll is a symptom as well as a cause: it reads a file to learn what the process already knows.

### 2. Fog canvas is re-rasterised on every state change (certain, Phase 1)

`SceneStore.changed()` notifies on every setter with no equality check. `rebuild()` calls `rebuildFog()` unconditionally. `rebuildFog()` clears and refills a full map-resolution canvas and re-uploads it as a texture. A token move therefore costs a full-resolution fog re-raster even though fog did not change.

For a 4096 × 4096 map, a full RGBA canvas is 64 MB. Re-uploading that on every token move is the hitch a GM will feel first when the map is large. The fix is in wave 3: compare the fog inputs and skip the work when they are unchanged.

### 3. Visibility is O(walls²) per light (arithmetic, Phase 1)

`visibility_polygon` probes every wall endpoint at three angles, and for each probe it tests every wall. For `W` walls there are `2W` endpoints, `6W` probe rays, and `6W × W = 6W²` segment tests per light. The code's own comment says this.

For the figure in `ARCHITECTURE.md`, a 500-wall room:

- Probes: 6 × 500 = 3,000 rays
- Segment tests: 3,000 × 500 = 1,500,000 ray-segment tests per light
- At an assumed 5 to 10 ns per test in optimised Rust, that is roughly 7 to 15 ms per light.

That is an order-of-magnitude estimate, not a measurement, and it does not support the architecture document's claim of "well under 1 ms". Two consequences. The claim should be corrected in the document. And the spatial hash the code mentions is needed before a large scene, not after: for a 500-wall scene with a uniform grid, a ray only tests walls in the cells it crosses, which is a large reduction. Build the benchmark first, then decide.

Because visibility is event-driven, not per frame, 15 ms per light is survivable when a wall is edited and unacceptable when a token moves and the GM is watching a fog update. Keep visibility out of the per-move path: fog depends on walls and on light position, and token movement changes neither, except for attached lights (currently skipped).

### 4. The render loop runs at display rate regardless of change (certain, Phase 1)

`renderer.setAnimationLoop(() => renderer.render(scene, camera))` renders every frame whether anything changed or not. On a laptop that is wasted power and heat. On a TV box it is the difference between quiet and a fan. Render on dirty: keep the loop but skip `render` unless the store, the camera or an animation changed. Wave 3.

Animated lights (flicker, wave 4) will need continuous rendering. Make that an explicit flag set by the lights that flicker, so a static scene goes idle.

### 5. One mesh per token and per-token texture updates (plausible, Phase 1 late)

Each token is its own `Mesh` with its own `MeshBasicMaterial`. That is correct and simple until the count rises. The architecture defers instancing to about 150 tokens. A Phase 1 scene will have 10 to 40. Do not build instancing now. Do make sure that a token drag touches one mesh and not all of them: `rebuildTokens` currently iterates every token on every change, which is fine at this count and should be noted for when it is not.

## Smaller items

- `rebuildTokens` allocates a `Set` on every call. Negligible now; zero-allocation loops are a stated goal in the architecture, so fix when the loop is restructured.
- `state_hash` serialises the whole `State` including the unbounded `rolls` vector on every append. After a long session that is a large, growing JSON string per event. The fix is to hash incrementally or to hash only the snapshot-relevant fields. Revisit after H3, because the snapshot makes the full hash optional.
- `tokensFromState` and the GM app rebuild the token array in full on every poll. Harmless at this count, and it disappears when the poll does.
- Texture decode: the map is loaded with `TextureLoader` and an `Image` decode in the app, which decodes twice. A single decode path avoids the duplicate. Low priority.
- `ResizeObserver` triggers `applyCamera` and `renderer.setSize` on every resize event. Acceptable; throttle only if a resize drag stutters.

## What to measure, and how

The benchmark set is small and should live in `crates/vtt-core/benches/` and `crates/vtt-host/benches/`, run on a schedule or a label, never on every PR.

| Benchmark | Measures | Expected to expose |
|---|---|---|
| `apply_throughput` | events per second through `apply` | Any accidental allocation in the hot path |
| `visibility_500_walls` | one light, 500 walls, against the 2 ms budget (proposed) | Item 3 above, with a real number |
| `journal_open_10k` | open time, with and without a snapshot | Item 1 above |
| `state_hash_long_session` | hash time at 1k and 10k rolls | The `rolls` growth in smaller items |

For the renderer, the measurement is a frame-time trace in the browser, recorded from the GM console with the scene in `examples/yarrow-hollow` and then with a generated 300-wall scene. Keep the generated scene in `tools/`, next to `gen-example-assets.py`, so the test is repeatable.

## Target hardware

Pick it once and write it down. Suggested: a 2020-era integrated-GPU laptop for the GM, and a Raspberry Pi 5 as the floor for the homelab signalling host (signalling is not performance-sensitive; the Pi is a credibility target for the self-hosted audience, not a rendering target). The GM console should not be expected to run on a Pi.
