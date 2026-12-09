# Tablelight — Architecture

Design document for a local-first virtual tabletop: the speed of Owlbear Rodeo, the plain-text knowledge management of Obsidian, the lighting and fog of Foundry VTT — without cloud hosting, subscriptions, Docker, or port forwarding.

## 0. Load-bearing decisions

1. **Authoritative event-sourced Rust state machine, not a CRDT.** One GM, five players, narrow intents. The event log is also the save file, the undo system, and the replay test harness.
2. **WebRTC lives in TypeScript on both ends.** The GM's webview already ships a complete WebRTC stack. Rust owns truth and disk; it never touches sockets.
3. **`apply(state, event)` is a pure, deterministic Rust function compiled to wasm**, used by the GM (native), players (wasm), and property tests. One seam, three adapters.
4. **Assets are content-addressed and pre-processed at import** (blake3 → WebP pyramid), so "a 15 MB map to 5 players" is really "a 2 MB WebP, sent once, cached in IndexedDB forever".

## 1. Monorepo & shared code

pnpm workspaces for TypeScript, a Cargo workspace for Rust, no build orchestrator beyond `pnpm -r` and a `justfile`.

```
vtt/
├── crates/
│   ├── vtt-core/     # PURE domain: State, Event, apply, dice, visibility. → wasm
│   ├── vtt-host/     # Tauri backend: vault IO, watcher, assets, event log
│   └── vtt-signal/   # signaling relay (axum + tokio-tungstenite via axum's ws)
├── apps/
│   ├── gm/           # Tauri frontend — React
│   └── player/       # player web app — vanilla TS, <150 KB gz
└── packages/
    ├── protocol/     # GENERATED types (tauri-specta) — never hand-edited
    ├── render-core/  # Three.js layers, cameras, shaders — shared GM+player
    ├── net/          # WebRTC peer wrapper, backpressure pump, reconnect FSM
    └── rulesets/     # dnd5e-2024.yaml, pf2e.yaml… (data, not code)
```

### The Rust ↔ TypeScript seam

**Rust owns state and bytes; TypeScript owns pixels and sockets.** Neither re-implements the other's job.

| Concern | Home | Why |
|---|---|---|
| Frontmatter/MD parse + validation | Rust `vtt-core` | one parser; TS gets generated types, never touches YAML |
| File watching, reload, conflict detection | Rust `vtt-host` | inotify / FSEvents / ReadDirectoryChangesW |
| Asset pipeline: hash, resize, WebP, chunking | Rust `vtt-host` | native encode speed; store lives next to disk |
| Event log append, snapshots, crash recovery | Rust `vtt-host` | fsync policy is a Rust decision |
| `State`, `Event`, `apply`, hash | `vtt-core` → **wasm** | determinism proven once; players replay the same bytes |
| Dice grammar + RNG | `vtt-core` | host-authoritative, seeded for replay |
| Visibility polygons / LOS | `vtt-core` → wasm | same crate native on GM, wasm in browsers |
| Three.js scene graph, layers, input | TS `render-core` | GPU + DOM interop is JS-shaped |
| WebRTC peer connections | TS `net` | both webviews ship a real stack (Linux caveat: §6) |
| UI | per app | GM: React; player: vanilla TS |

`tauri-specta` generates the TS side of every IPC command/event from the Rust signatures. `packages/protocol` is build output, not source.

```mermaid
flowchart LR
  subgraph GM["GM machine — Tauri v2"]
    UI["GM UI (React)"] --> RC["render-core (Three.js)"]
    UI <--> |"typed IPC (tauri-specta)"| HOST["vtt-host (Rust)"]
    HOST --> VAULT[("Vault files on disk")]
    NET["net (WebRTC)"] --> RC
    HOST --> |"event envelopes"| UI
  end
  NET <--> |"DataChannels: state + bulk"| PL["Player browsers (wasm core)"]
  UI -.-> |"SDP/ICE handshake only"| SIG["vtt-signal"]
  PL -.-> SIG
```

## 2. Obsidian-compatible vault

### Folder structure

```
Yarrow-Hollow-Campaign/
├── .vtt/                          # machine state — Obsidian never looks here
│   ├── session-2026-12-08.ndjson  # the event log (append-only)
│   ├── snapshots/                 # state snapshot every N events
│   └── cache/
├── assets/
│   ├── maps/                      # original PNG/JPEG as dropped
│   ├── tokens/  portraits/  audio/
│   └── derived/                   # WebP pyramids + fog masks, app-managed, watch-excluded
├── Scenes/  Actors/PCs/  Actors/NPCs/  Journals/  Sessions/  Templates/
└── Campaign.md
```

**The core split:** files are the source of truth for *definitions* (scene setup, actor sheets); the event log is the source of truth for *session state* (positions, damage, fog). Render state composes them: `f(definitions, sessionEvents)`. External edits and live session state therefore cannot fight each other.

### Scene file

```yaml
---
type: scene
id: yarrow-hollow
schema: 1
name: Yarrow Hollow
map: assets/maps/yarrow-hollow.webp        # derived, what players see
map_size: [1120, 840]
map_source: assets/maps/yarrow-hollow.png  # original, GM-kept
grid:
  type: square            # square | hex-pointy | hex-flat | none
  cell: 70                # px per cell in map pixels
  origin: [140, 70]
walls:
  - { a: [140, 70],  b: [210, 70],  kind: wall }
  - { a: [210, 70],  b: [210, 210], kind: door, closed: true }
  - { a: [280, 70],  b: [280, 140], kind: window }
lights:
  - id: torch-bar
    pos: [245, 105]
    cell_radius: 12
    color: "#ff9a3c"
    intensity: 0.85
    flicker: true
  - id: grimms-lamp
    attached: "[[Grimm Wedge]]"
    cell_radius: 6
    color: "#7ab8ff"
fog:
  mode: explored          # off | revealed | explored
  mask: assets/derived/yarrow-hollow.fog.png
pins:
  - { id: crack, pos: [525, 175], label: "Loose masonry", link: "[[Secret Door]]" }
audio:
  ambient: assets/audio/forest-night.ogg
  volume: 0.4
---
# Yarrow Hollow
GM notes in the body.
```

### Actor file

```yaml
---
type: actor
id: grimm-wedge
schema: 1
name: Grimm Wedge
kind: pc                        # pc | npc | monster
token: assets/tokens/grimm.png
token_size: medium              # medium | large | huge | gargantuan
core:                           # the ONLY fields the engine reads
  hp: 34
  max_hp: 40
  ac: 16
  speed: 30
  vision:
    range: 6                    # cells
    mode: darkvision            # normal | darkvision | blindsight
    tint: "#7ab8ff"
system:                         # opaque to the engine
  ruleset: dnd5e-2024
  level: 5
  abilities: { STR: 16, DEX: 14, CON: 14, INT: 10, WIS: 12, CHA: 10 }
conditions: []
---
## Background
```

Engine needs exactly seven facts to render and sync a token; everything else is the ruleset package's problem. "System-agnostic" is honestly a tiny engine core plus opaque payloads, not a universal schema.

### Watching for external edits without write conflicts

- `notify` + `notify-debouncer-full`, 300 ms quiet period, one `VaultChanged{paths}` batch.
- Classify every path (`vtt-host::classify`): definition `.md` → re-parse+validate; asset → re-hash, bump content id; `assets/derived/` + `.vtt/` → ignored; `.obsidian/` → ignored. Content-hash equality filters no-op self-writes — that is what kills watcher loops.
- Reload = re-parse changed file → validate → diff → `DefinitionUpdated` envelope to clients. Editing an NPC's AC in Obsidian lands in ~300 ms and moves nobody's token, because positions live in the event log.
- **The app never silently writes files the human owns.** Only fog masks/WebP derivatives (into `assets/derived/`), session exports, and an explicit "sync sheet to file" flow — all temp-file + atomic rename after an mtime + content-hash check; stale-on-disk → side-by-side conflict dialog. Obsidian users fear data loss above every other feature.
- Warn when the vault lives in a Dropbox/iCloud/Resilio folder; `vtt doctor` checks.

## 3. Sync: authoritative events, not a CRDT

| | Yjs/Automerge | Authoritative event log (chosen) |
|---|---|---|
| Conflict model | merges concurrent edits | GM resolves (rare; two writers) |
| Source of truth | binary update log — hostile to "the files are the campaign" | ndjson you can grep; snapshots export to Markdown |
| Late join | compacted doc state | snapshot + replay since `last_seq` |
| Undo / rewind to seq N | painful | trivial: truncate log, re-broadcast |
| Rust integration | yrs = second runtime | `apply` is the wasm core |
| Cost when no concurrency | pays merge complexity anyway | none |

VTTs are not collaborative-editing-shaped. A player's intent is "move my token", not "co-edit this document". The one CRDT-friendly case — simultaneous freeform drawing — is solved with GM-ordered strokes.

```rust
// The contract. Pure, deterministic, total — the wasm core.
fn apply(state: &mut State, event: &Event) -> Result<(), ApplyError>;
```

Determinism rules, enforced by tests: no wall-clock reads inside `apply`; `BTreeMap` everywhere (HashMap iteration order is a desync generator); **dice carry a seed, not a result** — replaying the log reproduces every roll bit-for-bit. Property tests: random event sequences must produce identical state hashes in native and wasm builds.

```mermaid
sequenceDiagram
  participant P as Player (reconnect)
  participant G as GM host
  P->>G: HELLO { room, client_id, last_seq=4812 }
  G->>P: SNAPSHOT { seq=4900, state }
  G->>P: EVENTS 4901..now (batched ndjson)
  P->>G: STATE_HASH confirm
  Note over P,G: mismatch → host resends snapshot; hash compare every 10 s
```

### Moving a 15 MB map without stalling state

Import-time preprocessing makes it a ~2 MB WebP (plus 1024 px preview) stored under its blake3 hash. Hash = asset id = cache key = dedupe key.

1. **Two DataChannels per peer:** `state` (reliable, ordered — events, chat, rolls) and `bulk` (reliable, ordered — asset chunks). A map transfer can never queue behind, or in front of, an event.
2. **16 KiB chunks** — the only size every browser's SCTP agrees on.
3. **Backpressure via `bufferedAmount`:** pause above 4 MB, resume on `bufferedAmountLowThreshold` = 1 MB. This is the detail that separates a working pump from a stalled one.
4. **Send once per peer, cache forever:** IndexedDB keyed by hash, `navigator.storage.persist()` so the browser can't evict a campaign mid-session, LRU eviction past `storage.estimate()` headroom.
5. **Preview-first staging:** the 1024 px preview (~150 KB) arrives instantly; the full texture decodes behind it.
6. LAN play needs no special code: ICE host candidates connect same-subnet peers directly at LAN speeds (mDNS `.local` candidates handle discovery).

GM uplink is the bottleneck: ~2.5 MB × 5 peers per new scene ≈ 5 s of background pumping on a 20 Mbps uplink. Peer relay (holders of a hash serve it to others) is a Phase 4 optimization; do not build it early.

### NAT traversal at ~zero cost

| Piece | Choice | Cost |
|---|---|---|
| Signaling | `vtt-signal`: WS relay of SDP/ICE keyed by 6-char room code, zero persistence | $4 VPS, or a homelab box behind `tailscale funnel` (reference deployment), or anywhere with WSS |
| STUN | `stun.cloudflare.com` (free, unlimited) + Google as secondary | $0 |
| TURN | Cloudflare Realtime TURN — 1 TB/mo free egress, $0.05/GB after, ≤48 h credentials | effectively $0: a data-channel VTT is KB/s, not video Mbps |
| Fallback | STUN fails (~10–20%: CGNAT, symmetric NAT, phone hotspots) → clear error + LAN-mode instructions | $0 |

TURN is last-priority in ICE so it only carries traffic when direct pathing fails. Self-hosted coturn documented for the zero-external-service purists.

## 4. Rendering pipeline

### Layers (painter's order)

| # | Layer | Implementation | Notes |
|---|---|---|---|
| 0 | Base map | one textured quad, sRGB, anisotropy 8 | preview→full swap on decode |
| 1 | Grid | **shader-drawn in the map material** (fract/fwidth) | zero geometry, crisp at every zoom |
| 2 | Tokens | planes; atlas + InstancedMesh past ~150 tokens | per-instance visibility flag for GM-hide |
| 3 | Walls | debug lines only | geometry feeds the visibility engine |
| 4 | Dynamic lighting | per-light radial shadow map (FBO) → additive composite | § below |
| 5 | Fog of war | fullscreen post pass: `map × light × (explored × currentVis)` | unexplored=black; explored-unlit=desaturated |
| 6 | Drawing | one Canvas2D-uploaded texture | one draw call; syncs as stroke events |
| 7 | UI | HTML/DOM overlay | pings, measurements, crisp text |

**2.5D means layered parallax + shader effects, not a z-axis.** Renderer: WebGL2 (`WebGLRenderer`), not WebGPU-first — player laptops and older WebKit are first-class.

### Line of sight and fog — two engines

**A. Visibility polygons (WASM, event-driven) → explored mask.** Angular sweep over wall endpoints; a uniform spatial hash prunes segment candidates, putting a 500-wall room well under 1 ms in Rust/wasm. Recompute only when dirty; static lights compute once per scene edit. Polygons rasterize into the persistent R8 explored mask (max-blend accumulation), stored in `assets/derived/`, surviving sessions.

**B. Radial shadow maps (GPU, per-frame) → live light.** For each light, render wall quads depth-sorted from the light's POV into a 1024×1 R32F texture; the light shader compares fragment depth against it, with penumbra softness from the light's radius. O(walls) per frame and **soft edges are free** — the look Foundry gets from expensive CPU sweeps, without the cost.

```mermaid
flowchart LR
  ST["State store"] --> |"dirty?"| SW["WASM sweep → vis polygons"]
  SW --> EM["Explored mask (R8, persistent)"]
  ST --> LIGHTS["Per light: radial shadow FBO"]
  WALLS["Wall geometry"] --> LIGHTS
  LIGHTS --> LT["Light texture (half-res)"]
  MAP["Map quad"] --> COMP["Composite: map × light × fog"]
  EM --> COMP
  LT --> COMP
  COMP --> OUT["Screen"]
```

### Performance bottlenecks

| Bottleneck | Symptom | Mitigation |
|---|---|---|
| 4096² RGBA textures (64 MB+ VRAM each) | context loss on integrated/mobile GPUs | probe `MAX_TEXTURE_SIZE`; downscale on import; pyramids per scene |
| Per-frame `texImage2D` of large images | hitches on scene switch | `createImageBitmap` + async upload, scene-change only |
| Fullscreen overdraw (map+lights+fog passes) | fill-rate death on Intel iGPU | half-res light buffer, mediump where legal, `antialias: false` |
| Token draw calls | 60→20 fps at ~500 tokens | atlas + instancing (deferred until the number forces it) |
| GC pressure in the render loop | periodic frame spikes | preallocated typed arrays; zero per-frame allocation; 20 Hz move events + client interpolation |
| Un-throttled drag events | network saturation, stutter | token owner predicts locally, emits ≤20 Hz; everyone else interpolates |

## 5. Phased roadmap

| Phase | Theme | Exit criterion | Rough shape |
|---|---|---|---|
| **1** | Local-only MVP | a real session on a TV/laptop | 6–8 wks solo, AI-leveraged |
| **2** | P2P | a remote player joins by link and forgets it's P2P | +4–6 wks |
| **3** | Tabletop depth | second system (PF2e) drops in as data only | ongoing |
| **4** | Ecosystem | strangers host without reading docs | ongoing |

**Phase 1 must-haves:** vault open/create; scene load + Obsidian round-trip; map render w/ zoom/pan; square grid only; grid-snap token drag; walls + LOS dynamic lighting (the wasm sweep — the differentiator); fog reveal brush + explored persistence; static lights; dice parser + roller with roll log; asset import + WebP pipeline; **event log + snapshots from day one** — Phase 2 becomes "broadcast what you already have" instead of a rewrite; wall-tracing tool (imports depend on it).

**Phase 1 explicit cuts:** multiplayer of any kind; hex grids (store cell coords abstractly so hex is additive); interactive doors/windows; audio; initiative tracker; sheet UI; drawing tools; measurements beyond a ping; 3D dice; rulesets beyond dice; AI; peer relay; mobile layout.

Phase 2: signaling + ICE, two-channel DataChannel pump, IndexedDB caching, reconnect/late-join, player cursors/pings, Foundry scene/actor importer, Owlbear image import.
Phase 3: sheet UI + ruleset YAML schema, interactive doors, audio ambience, draw/measure, hex, 3D dice.
Phase 4: peer relay, SRD compendium import, Ollama RAG over the vault (opt-in, off by default), packaging + auto-update.

## 6. Critical risks

| # | Failure mode | Why it bites | Mitigation |
|---|---|---|---|
| 1 | WebRTC disconnect + state divergence | home Wi-Fi sleeps, phones lock, ICE restarts; naive clients desync silently | event log + `last_seq` replay is already the design; 5 s heartbeat; ICE restart before full re-offer; blake3 state-hash compared every 10 s, mismatch → snapshot resend; visible "resync" button; replay determinism proven by property tests |
| 2 | File-watcher loops & sync-folder corruption | the app writes `assets/derived/`, triggers its own reload; Dropbox tombstones half-written assets | content-hash no-op filtering, derived dir watch-excluded, atomic writes, sync-folder detection in `vtt doctor`, conflict dialogs that never auto-overwrite |
| 3 | Browser memory/GPU ceilings on player devices | 4K texture × several scenes + IndexedDB = context loss on an old laptop; browsers evict storage under pressure | GPU caps probe + downscale, scene unload on switch, texture pyramids, `storage.persist()`, KTX2 escape hatch |
| 4 | GM uplink saturation | five players × every scene change through one home connection | import-time WebP (5–10× shrink), hash dedupe, preview-then-full staging, per-peer backpressure, peer relay in Phase 4 |
| 5 | WebView platform drift | Linux WebKitGTK's WebRTC/GPU support varies by distro; macOS WKWebView kills private-API workarounds; `tauri-driver` has no macOS support | data channels verified on WKWebView/WebView2; keep `render-core` browser-pure so any bug reproduces in plain Chrome; test Linux GM builds early; escape hatch: local WS relay over Tailscale; "known WebView differences" doc from week one |

Two discipline risks round this out, because they are the ones that actually kill projects like this:

- **Scope creep.** The Phase 1 cut list is the mitigation. Reread it before adding anything to Phase 1.
- **Hand-edited YAML breakage.** Generated JSON Schema + `vtt doctor` reporting errors like a compiler, not a stack trace.

## 7. Locked product decisions (Dec 2026)

| Decision | Choice |
|---|---|
| First ruleset | D&D 5e — `dnd5e-2014` / `dnd5e-2024` as separate data packages |
| Primary player device | laptops/desktops (pointer-first, no touch work in Phases 1–2) |
| Signaling/TURN | homelab-first: `vtt-signal` on a Pi behind `tailscale funnel`; Cloudflare STUN + 1 TB-free TURN as fallback; coturn documented for purists |
| Content import | Foundry maps/tokens/scenes + Owlbear images are Phase 1–2 must-haves |
| Fog default | fog + LOS on, GM sees all — role-based layer visibility is therefore a Phase 1 must, not a nicety |
