# Tablelight

[![CI](https://github.com/sleuthy-sloth/tablelight-app/actions/workflows/ci.yml/badge.svg)](https://github.com/sleuthy-sloth/tablelight-app/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-stable-DEA584?logo=rust&logoColor=white)
![TypeScript](https://img.shields.io/badge/typescript-strict-3178C6?logo=typescript&logoColor=white)
![Status](https://img.shields.io/badge/status-pre--alpha-orange)

Your campaign is a folder of notes. Your table is a screen — in the room, or across three time zones.

No cloud service, no subscription, no Docker container, no port forwarding. A table console for in-person RPGs that plays just as well online: the GM runs a desktop app, the campaign is a folder of Obsidian-compatible Markdown, and the map goes on the TV (or on everyone's screen, in Phase 2).

Tablelight exists because three things I want have never shipped in the same app:

- **Owlbear Rodeo's frictionlessness** — the GM opens an app, players open a URL, dice roll in seconds. No "setting up a server" step.
- **Obsidian's plain-text files** — the campaign is a folder of Markdown + YAML frontmatter you can edit, sync, and version like any other notes. Open it in Obsidian *while the game runs*; edits hot-reload.
- **Foundry VTT's visual polish** — dynamic line-of-sight lighting and soft fog of war at 60 FPS, without anyone running a server.

## Why not just use…

| | Needs a server | Your files | Lock-in | Cost |
|---|---|---|---|---|
| Foundry VTT | yes — self-hosted or rented | proprietary DB + JSON | mild | $50 + hosting |
| Owlbear Rodeo | no | images on their cloud | yes | freemium |
| Roll20 | no | their database | yes | subscription |
| **Tablelight** | **no — the GM's machine is the server** | **Markdown you own** | **no** | **free, open source** |

## Status: pre-alpha

The full design is documented in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). What exists today:

- `crates/vtt-core` — the event-sourced state machine and deterministic dice (blake3-seeded, replay-safe), plus the campaign definition types (scenes, actors). This exact code runs native on the GM and compiles to wasm for player browsers; peers detect desync by comparing a state hash.
- `crates/vtt-signal` — the minimal WebRTC signaling relay: 6-character room codes, zero persistence, nothing written to disk. Runs on a $4 VPS or a homelab box behind `tailscale funnel`.
- `packages/render-core` — the shared Three.js renderer both apps build on: map quad, shader-drawn grid, and token layers are live, with cursor-anchored zoom and pan.
- `crates/vtt-host` — the vault layer: Obsidian-compatible frontmatter parsing with compiler-style errors, the append-only session journal (replay, snapshots, corrupt-log detection), and the live file watcher that turns external edits into typed events behind a content-hash no-op filter.

What doesn't exist yet: the Tauri desktop shell, dynamic lighting + fog rendering, token interaction, P2P. The roadmap is honest about the order.

## How it fits together

```mermaid
flowchart LR
    subgraph GM["GM machine — Tauri v2"]
        UI["GM console (React)"] --> RC["render-core (Three.js)"]
        UI <--> |"typed IPC (tauri-specta)"| HOST["vtt-host (Rust)"]
        HOST --> VAULT[("Markdown vault on disk")]
        NET["net (WebRTC)"] --> RC
        HOST --> |"event envelopes"| UI
    end
    NET <--> |"DataChannels: state + bulk"| P["Player browsers (wasm core)"]
    UI -.-> |"SDP/ICE handshake only"| SIG["vtt-signal"]
    P -.-> SIG
```

The load-bearing rules:

1. **Rust owns state and bytes; TypeScript owns pixels and sockets.**
2. **One pure function** — `apply(state, event)` — runs on the GM (native), players (wasm) and in tests. Same events, same state, bit for bit; divergent peers are caught by a blake3 state-hash compare, not by squinting.
3. **Files are the source of truth for definitions; the event log is the source of truth for session state.** Editing an actor's AC in Obsidian mid-session cannot corrupt token positions, because they live in different layers.
4. **Assets are content-addressed** — blake3 hash, WebP pyramid at import. A map transfers once per peer, caches in IndexedDB by hash, and never transfers again.

## The vault

A campaign is a folder. Obsidian is a first-class editor for it — including mid-session.

```yaml
---
type: scene
id: yarrow-hollow
name: Yarrow Hollow
map: assets/maps/yarrow-hollow.webp
map_size: [1120, 840]
grid:
  type: square
  cell: 70              # px per cell in map pixels
  origin: [140, 70]
walls:                   # line-of-sight + movement blockers
  - { a: [140, 70], b: [210, 70], kind: wall }
  - { a: [210, 70], b: [210, 210], kind: door, closed: true }
lights:
  - id: torch-bar
    pos: [245, 105]
    cell_radius: 12
    color: "#ff9a3c"
    intensity: 0.85
    flicker: true
fog:
  mode: explored         # off | revealed | explored
  mask: assets/derived/yarrow-hollow.fog.png
---
The goblin sentries rotate every two hours. See [[Secret Door]].
```

Actor files carry a tiny engine-read `core` (hp, ac, speed, vision, token image) and an opaque `system:` block owned by a data-only ruleset package (`dnd5e-2024.yaml` first). Full schema examples in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Roadmap

| Phase | Theme | Exit criterion |
|---|---|---|
| **1 — Local-only MVP** | vault IO, map render, tokens, walls + LOS lighting, fog, dice | a real session runs on one screen or a TV |
| **2 — P2P** | signaling, WebRTC DataChannels, asset transfer, reconnect | a remote player joins by link and forgets it's P2P |
| **3 — Tabletop depth** | sheet UI, doors, audio, drawing, hex | a second system drops in as data only |
| **4 — Ecosystem** | peer relay, Foundry/Owlbear import, opt-in local AI (Ollama) | strangers host without reading docs |

Phase 1 explicitly cuts: multiplayer, hex grids, audio, initiative tracker, character sheet UI, drawing tools, 3D dice, AI. The full cut list and rationale are in the architecture doc (§5).

## Development

Prereqs: Node 22+, pnpm 9+ (`corepack enable`), Rust stable via rustup (`--profile minimal` is enough).

```bash
pnpm install
pnpm typecheck               # all TS packages
pnpm build                   # vite builds for both apps
cargo test                   # event core, vault classifier, signaling

pnpm --filter player dev     # player page → http://localhost:5173
pnpm --filter gm dev         # GM console frontend
cargo run -p vtt-signal      # signaling relay → ws://localhost:3001
```

### See it running (dev loop)

```bash
cargo run -p vtt-dev -- examples/yarrow-hollow   # vault dev server → :3100
pnpm --filter gm dev                             # → http://localhost:5173
```

The GM page loads the Yarrow Hollow demo scene from `examples/yarrow-hollow/` — checkerboard battlemap, a 70 px grid drawn by the map shader, two tokens placed by the checked-in session journal (one hidden, rendered at 35% opacity because the GM sees everything), and fog of war computed from the scene's walls + torch (CPU visibility sweep in `vtt-core`, rasterized event-side in the renderer). **Drag a token** — the drop POSTs an authoritative `TokenMoved` event that appends to the journal, and the state hash comes back in the ack. Demo sessions mutate `examples/yarrow-hollow/.vtt/session.ndjson`; `git restore` that file to reset the demo. `vtt-dev` is a temporary harness until the Tauri shell replaces it; it traversal-guards every path and parses definitions through the same code the real app will use.

| Path | What |
|---|---|
| `crates/vtt-core` | Pure domain: events, `apply`, dice, definitions, visibility sweep. Compiles to wasm |
| `crates/vtt-host` | Tauri backend: vault IO, watcher, asset pipeline, event log |
| `crates/vtt-signal` | Signaling relay (axum, one file, no state) |
| `apps/gm` | GM console — React + Vite (Tauri shell is a Phase 1 task, see its README) |
| `apps/player` | Player page — vanilla TS, no framework, <150 KB gz target |
| `packages/render-core` | Shared Three.js renderer |
| `packages/net` | WebRTC peer seam (lands in Phase 2) |
| `packages/protocol` | Generated TS types (tauri-specta) — build output, never hand-written |
| `packages/rulesets` | Data-driven ruleset packages (`dnd5e-2024.yaml` first) |
| `docs/ARCHITECTURE.md` | The whole design, trade-offs included |

## Design decisions

1. **Event sourcing, not a CRDT.** One GM authority, five players, narrow intents. The log is also the save file, the undo system, and the replay test harness. (Details: §3 of the architecture doc.)
2. **Markdown + YAML, not a database.** The campaign must outlive the app. Obsidian compatibility is a feature, not a concession.
3. **WebRTC in TypeScript on both ends.** The webviews already ship a complete stack; one protocol implementation, debuggable in Chrome.
4. **WebGL2 before WebGPU.** Player laptops and older WebKit builds are first-class.
5. **Seeded authoritative rolls.** The host rolls; the seed rides on the event, so replaying a session reproduces every roll exactly.

## License

[MIT](LICENSE) — © 2026 Steven Koehl.
