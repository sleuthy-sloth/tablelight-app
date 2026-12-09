# 15 — Online Play

Online play is a hard requirement. This file takes that seriously, because it changes three things the earlier documents got wrong or left implicit:

1. `12-product-elevation.md` framed remote play as "an add-on for the week someone is travelling". That was wrong. Remote play is a first-class arrangement, and a VTT that cannot do it is a niche tool in 2026. The reframe to a table console survives — but as *positioning and sequencing*, not as architecture.
2. Fog of war becomes a per-observer problem, which the in-person framing had hidden. This is the one genuinely hard thing in this file.
3. The wasm core, which `ARCHITECTURE.md` treats as foundational and I flagged as unenforced, may not be needed at all. There is a much cheaper player client. That is the single largest scope reduction available.

## Three arrangements, one product

| Arrangement | Who is where | What the table sees | Transport |
|---|---|---|---|
| **Room** | Everyone in the room, map on a TV | One shared party view | LAN, or in-process |
| **Hybrid** | Most in the room, one or two remote | Party view on the TV, personal view per remote player | WebRTC for the remote peers only |
| **Remote** | Everyone apart | Personal view per player | WebRTC |

The product must do all three, and the reason it can do all three cheaply is that **they are the same mechanism with different observers** (see "One view feed, three observers"). The TV is a client with role `table`. A remote player is a client with role `player`. The GM console is the authority. Nothing is special-cased except which observers exist.

This also means the console positioning and online play do not conflict: the TV view built in Phase 1 and the remote player built in Phase 2 are the same app talking over the same feed, with the transport swapped. Building the TV as a second window *inside* the GM process is cheaper today, but it exercises none of the remote path and gets thrown away. See "Sequencing".

## The hard problem: fog is per observer

`ARCHITECTURE.md` computes visibility from the scene's lights and renders one fog layer. That is correct for a TV where everyone looks at the same screen. It is wrong for remote play, where two players in different rooms must see different things.

This is the one place where the in-person framing genuinely hid work, and it is worth being precise about what it costs.

**The model needs a vision mode**, on the scene:

```yaml
fog:
  mode: explored
  vision: party        # party | per-token | none
  explored: shared     # shared | per-token
```

- `party` — the union of all PC tokens' vision. One mask. Correct for a TV, and the default.
- `per-token` — each PC gets only its own token's polygon plus the static lights it can see. Required for remote and hybrid.
- `none` — the GM has fog off; everyone sees the map.

**What it costs to compute.** The important realisation is that it is much cheaper than "multiply everything by five":

- Static lights are the same for every observer, because walls do not differ per observer. Compute their FOV **once**, share it. This is what `scene_light_fov` already does.
- Per-token vision is **one extra sweep per PC**, from that token's position, with that actor's `core.vision.range` and `core.vision.mode`. That field is already parsed and currently unused (`01-current-state-audit.md`), so the darkvision semantics — a PC with darkvision sees further in the dark than one without — become real here rather than being a schema decoration.
- So the cost goes from *L* sweeps to *L + N* sweeps per change, where L is lights and N is PCs. At L=5, N=5 that is double, not five times.

**What it costs to persist.** Per-player explored masks are the expensive part: one map-resolution mask per PC, each maintained forever. My recommendation is **`explored: shared` as the default even online**, with `per-token` available but off. The party walks together; a shared memory of where the party has been is the honest model of a group exploring a dungeon, and it costs one mask instead of five. A table that wants individual memory can turn it on and pay for it.

**The visibility index becomes mandatory, not optional.** `09-performance.md` estimated the angular sweep at 5–15 ms per light at 500 walls, and recommended waiting for a benchmark before building a spatial index. With per-token vision the sweep count doubles, and it now runs *while people are waiting over a network*. Build the index when `vision: per-token` lands, not before, and keep the benchmark to decide.

## The big decision: thin player client or fat wasm client

`ARCHITECTURE.md` says one pure `apply` runs on the GM natively, on players as wasm, and in tests. It is a good sentence and, for online play, it may be unnecessary work.

| | **Thin client** (recommended) | **Fat client** (as designed) |
|---|---|---|
| What a player runs | A renderer and a socket | `vtt-core` compiled to wasm, plus the renderer |
| Authority | GM is the only authority | GM is the authority; clients replicate |
| Desync possible | No, by construction | Yes, and needs detection |
| Desync detection | Not needed | State-hash compare every 10 s, snapshot on mismatch |
| Wasm toolchain | None | `wasm-bindgen`, a wrapper crate, a parity test suite in CI |
| Your own token feels | RTT behind (~30–80 ms on a DataChannel) | Instant, predicted locally |
| Debuggable | Yes, one implementation | Two implementations that must agree |
| Failure mode | Lag on your own move | Silent divergence |

**Recommendation: thin client for Phase 2.** The reasons:

- The game is turn-based and human-paced. A 60 ms delay between clicking a cell and your token settling is imperceptible next to the time it takes a player to decide what to do. This is the whole argument: prediction exists to hide latency that matters, and here it mostly does not.
- Divergence cannot happen when there is nothing to diverge. A single authority with a sequence number is a strictly simpler correctness story than two interpreters and a hash comparison. The architecture's own §3 table makes this argument for state (`GM resolves, no merge`); it applies just as well to the client.
- It removes the entire wasm pipeline from the critical path: no `cdylib`, no `wasm-pack`, no parity tests, no browser build of `vtt-core`. That is a large fraction of Phase 2's risk, gone.
- The security argument also improves. A fat client that can `apply` events is a client that believes its own history; a thin client can only render what the GM sent it, which is exactly the property you want for hidden tokens and unexplored fog. Hidden state must never reach a client that could apply events.

**What you keep:** the state hash stays, as a debugging instrument rather than a divergence detector. The host publishes `(seq, state_hash)`; a player reports the seq it has received. If those disagree, that is a *delivery* bug, not a determinism bug, and it is easier to diagnose. Keep `vtt-core` pure and wasm-buildable as an option, and keep the `cargo check --target wasm32` in CI as a cheap guard (`04-architecture-hardening.md` H8) — but do not build the wasm player until a measurement says players are waiting on their own token moves. If that day comes, the thin client is the perfect reference implementation to diff against.

This is a real reduction in the plan's scope and I would take it. `ARCHITECTURE.md` §0.3 should be amended to say "one pure `apply`, one authority" rather than "one pure `apply` in three places".

## Positions, interpolation, and why the model does not need to change

`04-architecture-hardening.md` H4 recorded that positions are integer cells and that grid-snap is the Phase 1 scope. Online play makes this feel like a problem, because a token that appears to teleport between cells looks broken over a network.

It is not a problem, and the fix costs almost nothing: **interpolate between cell centres in the renderer, not in the model.** A `TokenMoved` from `[2,2]` to `[3,2]` is rendered by easing the mesh from one cell centre to the other over ~150 ms. The state stays integer, deterministic, and identical everywhere; only the pixels move smoothly. The renderer already has a per-frame loop, so this is a per-token "current visual position" alongside the authoritative cell, exactly like the 20 Hz-interpolation note in `ARCHITECTURE.md` §4 — but with no sub-cell data in the event at all.

Do not add floats or fixed-point offsets to `TokenMoved` for this. Adding them would put a continuous quantity into the hashed state for a purely visual benefit, which is the exact trade `04-architecture-hardening.md` H5 exists to prevent. If free movement is ever wanted as a *gameplay* feature, add a separate variant; do not overload `TokenMoved` (H4 already says this).

## Authority, permissions, and the missing authorisation model

Right now `vtt-dev` accepts any event from any caller and `author` is a free string (`03-defects.md` D19). Locally that is harmless. Over a network it is the whole security model, and it does not exist.

**A player must not be able to move someone else's token, damage someone else's character, or reveal the map.** With a thin client this is straightforward because every event passes through one place — the host — but it has to be written:

- Every connection has an identity: `gm`, or a player bound to one `actor_id`.
- Every event is checked against a permission table before `apply`:

| Event | GM | Player |
|---|---|---|
| `TokenMoved` | any token | own token only |
| `TokenVisibility` | yes | no |
| `TokenPlaced`, `TokenRemoved` | yes | no |
| `DiceRolled` | yes | yes, own roll, seed drawn by host |
| `HpChanged` | yes | own character only |
| `SceneOpened` | yes | no |

- Rejected events return a reason, and the client shows the rejection rather than silently keeping its optimistic state. The GM console already does this rollback correctly (`apps/gm/src/App.tsx`); the player client must inherit it.
- The GM is trusted completely. There is no anti-cheat beyond this, and there does not need to be: the GM owns the campaign.
- **Turn it on before the first remote connection exists**, not after. Adding authorisation to a running event stream is exactly the kind of change that is cheap now and a source of subtle bugs later.

## One view feed, three observers

Design the boundary as a single abstraction, because it is what lets Phase 1's TV and Phase 2's remote players share code:

```
ViewFeed (host side)          → observer role + actor binding
  ├─ in-process (Phase 1 TV second window)
  ├─ LAN web client (Phase 1.5 / early Phase 2)
  └─ WebRTC peer (Phase 2 remote)
```

Each observer receives exactly:

- the scene definition (walls, lights, grid, map asset hash),
- the events since their `last_seq`,
- **their own filtered view**: which tokens are visible to them, and the fog state for their vision mode.

Filtering happens on the host, always, in one function. `04-architecture-hardening.md` H7 already states this as a rule ("filtered, not dimmed"); this is the concrete shape of it.

**One consequence worth naming: the LAN TV view is a security boundary.** If the TV is a browser page served by the GM's machine over the LAN, then `resolve_safe` (the path-traversal guard currently living in `vtt-dev`, `02-claim-vs-reality.md` H2) stops being a dev-harness nicety and becomes the thing standing between the local network and the user's filesystem. Consequences:

- It moves into `vtt-host` and gets fuzzed, not just unit-tested (`07-testing.md`).
- The LAN listener serves **only** `assets/` and the player bundle. It never exposes the vault root, `.vtt/`, or anything a scene does not reference.
- Joining requires a per-session token in the URL, so a stranger on the same café Wi-Fi cannot enumerate the map.
- The listener is **off unless the table view is in use**, and says so in the UI. A GM should never be surprised to learn their machine was serving files.

That last point matters for the product's pitch. "No server" has to remain literally true for the room case; a LAN page served for ninety minutes is not a server in the sense users fear, but the UI should say what it is doing.

## The connection experience, which is the actual support burden

P2P connection failure is where self-hosted products die, not in their rendering. `ARCHITECTURE.md` already knows this (10–20% direct-connection failure on CGNAT, symmetric NAT, phone hotspots). The plan for it:

- **Join by link, not by code.** The link carries the room and, if possible, a short-lived invite token. The six-character code is the fallback for reading aloud: `gridloom.app/j/K7M2QP`. The player types a display name and is in — no account, ever.
- **The first 3 seconds decide it.** Show what is happening: *connecting → negotiating → connected*. Never a spinner with no noun.
- **When it fails, say which failure.** "You're behind a NAT that won't allow a direct connection; try the TURN relay" is a different message from "the GM's app isn't running". `ARCHITECTURE.md` §3 already prescribes a clear error and LAN-mode instructions; make that a first-class screen with a copyable diagnostic.
- **TURN as a real fallback, not a footnote.** The architecture's Cloudflare TURN budget is fine and unused until someone needs it. Wire it in from the start of Phase 2 rather than discovering the need at a table.
- **A LAN escape hatch.** If WAN negotiation fails and people are in the same building, offer the LAN URL. This is also the hybrid case's rescue path.
- **Reconnect without drama.** Wi-Fi sleeps, phones lock, a laptop closes. `last_seq` replay is already designed; the player client needs a visible *reconnecting* state and a resync button, and the GM needs to see who is connected. Presence is a feature in remote play, not chrome.
- **Host presence.** The single worst moment in a P2P product is a GM who does not know whether players can see the map. Show connected players, always.

## Bandwidth and assets, now that it matters

In the room, a 15 MB map costs nothing. Online it is the whole problem, which is why the asset pipeline moves from "deferred" to "Phase 2 must" (`06-roadmap.md`):

- Import-time WebP and a 1024 px preview, content-addressed by blake3 — the design already exists in `ARCHITECTURE.md` §3, and the hash is already computed by the watcher.
- Preview first, full texture behind it.
- Two DataChannels: `state` and `bulk`, 16 KiB chunks, `bufferedAmount` backpressure at 4 MB / 1 MB.
- IndexedDB cache keyed by hash, `navigator.storage.persist()`, LRU past a storage headroom.
- The GM's uplink is the bottleneck: ~2.5 MB × remote peers per new scene. With the hybrid case that is one or two peers, which is the argument for hybrid being the *supported* online mode first.

## What changes in the plan

**Phase 1 (unchanged in content, one different decision).** The TV view still ships as a second window in the GM process, because it is cheapest and guaranteed to work. But the data it renders comes through the `ViewFeed` abstraction with the in-process implementation, so Phase 2 swaps the implementation rather than rewriting the app. The scene's `vision` and `explored` keys are parsed and validated in Phase 1 even though only `party` is implemented, so the format does not change later.

**Phase 2 becomes part of v1, not after it.** Revised order:

1. Permissions and identity. Before any remote connection.
2. `ViewFeed` over LAN: the TV as a browser client. This proves the filtering and the transport seam with zero NAT involved.
3. `vtt-signal` hardening: peer cap, idle timeout, message size, logging (`03-defects.md`, `11-risks-decisions.md` R-6).
4. WebRTC `bulk` + `state` channels; STUN; TURN as fallback; the failure screen.
5. Asset pipeline: WebP, preview, chunk pump, IndexedDB.
6. Late join and reconnect, with presence on both sides.
7. `vision: per-token` and per-player filtering, for remote players in different rooms.
8. Only then: measure whether a player waits on their own token. If yes, revisit the wasm client.

**Still cut** (`06-roadmap.md`): hex, audio, sheets, drawing, measurements beyond a ping, peer relay for assets, and 3D dice. Online play does not resurrect any of them.

## Risks specific to online play

| Risk | Why it bites | Mitigation |
|---|---|---|
| **Per-observer vision hidden state leaks** | A filtering bug shows players the whole map, or the GM's notes. It is invisible in testing and fatal in play. | One place filters; a test asserts a player feed contains no hidden token and no unexplored polygon (`07-testing.md`); build it before the first remote session |
| **Connection failure rate** | The 10–20% who cannot connect direct will be 100% of someone's first impression | TURN from the start; a diagnostic screen; a LAN fallback; hybrid-first so most tables only ever need one peer |
| **The GM's uplink** | Five peers × every scene through a home connection | WebP at import; preview-then-full; hybrid as the default supported online shape |
| **LAN listener as an attack surface** | Serving the vault over a café Wi-Fi | Serve only `assets/`; per-session token; off unless in use; fuzz the path guard |
| **Presence and trust** | A GM who cannot tell whether players can see the map will not use it | Show connected players and last-acked seq, always |
| **Scope** | Online is where every VTT's complexity concentrates | The permission model, the view feed and the asset pipeline are the whole of it; everything else is the same app |

## The honest correction to `12-product-elevation.md`

The reframe was about *where to be excellent first*, not about what the product is for. It still holds as sequencing: the room case is the cheapest complete loop to build and the sharpest thing to be known for. But the product must be *capable* of online play and say so plainly, because a VTT that cannot do it is a niche tool, and because a large share of real tables are hybrid at least some of the time.

What changes is the sentence in the README and the pitch, not the foundations:

> **Your campaign is a folder of notes. Your table is a screen — in the room, or across three time zones.**

That line covers both arrangements, which is why it survives this correction. The one that does not survive is anything implying that remote play is a later add-on.
