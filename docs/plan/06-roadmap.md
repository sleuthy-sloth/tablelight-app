# 06 — Roadmap

Revised from the repository's four phases. The changes are about sequencing and honesty of exit criteria, not about the destination.

## What changes from the current roadmap

1. **A wave 0 is added in front of Phase 1**, for data safety. The current Phase 1 begins with vault IO, which is right, but the journal that vault IO writes can be corrupted before vault IO is finished.
2. **Wasm becomes optional, not deferred.** The architecture treats "one `apply` in three places" as foundational. For online play it is not needed: a thin player client that renders what the GM sends is simpler, cannot desync, and leaks less hidden state. Keep `vtt-core` pure and wasm-checkable in CI, build the wasm client only if a measurement shows players waiting on their own token moves. See `15-online-play.md`.
3. **The TV/player *view* moves into Phase 1**, because the Phase 1 exit criterion names it. It is a local second window, not P2P. This is a reclassification, not new scope: the criterion already required it, and the current roadmap does not list it.
4. **Snapshot compaction and single-writer journaling become Phase 1 items**, not Phase 2 conveniences. Phase 2 is only "broadcast what you already have" if the thing you broadcast is cheap to read.
5. **The asset pipeline moves to Phase 2.** Import-time WebP matters when a map has to cross a network. On one machine, the original PNG loads fine. The hash is already computed by the watcher, so the Phase 2 work is the encoder and the pyramid, not the identity.
6. **Foundry and Owlbear import move to Phase 2**, behind wall tracing. Tracing your own room is a two-minute job; import is a compatibility surface with endless edge cases.

## Phase 1 — Local-only MVP

**Exit criterion**: a real session runs on one screen or a TV, and survives a power cut.

Content: waves 0–7 of `05-phase-1-worksheet.md`.

| Sub-milestone | Proven by |
|---|---|
| 1.1 Data safety | Wave 0 tests |
| 1.2 Campaign opens | Wave 1 |
| 1.3 Fast enough to forget | Wave 2 |
| 1.4 Renderer correct | Wave 3 |
| 1.5 Light and explored fog | Wave 4 (the differentiator) |
| 1.6 An editable scene | Wave 5 |
| 1.7 A runnable fight | Wave 6 |
| 1.8 A TV view | Wave 7 |

**Explicitly not in Phase 1** (unchanged from the repo's own cut list, plus three additions): multiplayer of any kind, P2P, wasm, the player *browser* page, hex grids, audio, initiative *tracker UI* (the roll log covers initiative), the character sheet UI, drawing tools, measurements beyond a ping, 3D dice, rulesets beyond the dice grammar, AI, peer relay, mobile layout, Foundry or Owlbear import, the asset WebP pipeline, and the `vtt doctor` command beyond a per-file error list in the UI.

**Additions to the cut list** worth naming explicitly because they are tempting: a ruleset engine, a plugin system, a cloud sync story, a hosted signalling service, and a marketing site.

## Phase 2 — P2P

**Exit criterion**: a remote player joins by link and forgets it is P2P.

**Online play is part of v1, not a sequel.** It is a confirmed requirement, so Phase 2 is the rest of the product rather than an optional later chapter. What this does *not* change is the order: the room case still ships first, because it is the cheapest complete loop and the foundation remote play sits on. The full online plan, including the per-observer vision problem that the in-person framing hid, is `15-online-play.md`.

Order inside the phase, because the current roadmap lists these in parallel and they are not parallel:

1. **Permissions and identity.** Before any remote connection exists: every connection is `gm` or a player bound to one actor, and every event is checked against the permission table in `15-online-play.md`. No wasm build is needed for this. (The wasm build is optional; see `15-online-play.md`.)
2. **The two-channel transport** in `packages/net`: state and bulk, 16 KiB chunks, `bufferedAmount` backpressure. Testable against a loopback peer without a browser.
3. **Signalling integration**: room codes, ICE with STUN, TURN as last priority, and the failure message for the 10–20% who cannot connect direct.
4. **Late join and reconnect**: HELLO with `last_seq`, snapshot plus replay, hash confirm every 10 s, resync button.
5. **Asset transfer** by hash, IndexedDB cache, `storage.persist()`, preview-then-full.
6. **Host-side limits on `vtt-signal`**: peer cap, idle timeout, message size. It is public infrastructure the moment it is deployed (see `11-risks-decisions.md` R-6).

**What makes this phase hard** is not WebRTC, which the webview already does. It is the reconnect and divergence path, and the fact that it can only be tested with two machines on two networks.

## Phase 3 — Tabletop depth

**Exit criterion**: a second system drops in as data only.

Content: sheet UI driven by a ruleset schema, interactive doors with state in the journal, audio ambience, draw and measure tools, hex grids, 3D dice, conditions with rules consequences, the `system` block validated against the package.

**The honest risk**: "a second system drops in as data only" is a claim that can only be tested by actually dropping a second system in. Do PF2e early in this phase as a spike, before building the sheet UI, because the sheet UI is where the universal-schema fantasy dies. If PF2e needs new engine fields, that is a Phase 1-vintage schema decision that just got expensive.

## Phase 4 — Ecosystem

**Exit criterion**: strangers host without reading docs.

Content: peer relay for asset serving, Foundry scene/actor import, Owlbear image import, SRD compendium import, opt-in local AI over the vault, packaging for Windows and macOS with auto-update, a hosted signalling reference deployment.

## The critical path

The only true blocker chain in the whole plan:

```
single-writer journal  →  snapshots  →  cheap state reads  →  reconnect replay (Phase 2)
stable ids            →  everything referencing actors  →  sheet UI (Phase 3)
wall tracing          →  usable scenes  →  import (Phase 2/4)
radial shadow maps    →  the product  →  launch
```

Everything else can be reordered without cost. These four cannot.

## What I would cut if time got short

Cut in this order:

1. The explored fog mask (ship current-visibility fog; it is still fine).
2. Conditions and the roll log UI (the dice still work in the console).
3. The ping and measurement tool.
4. The TV view — but then Phase 1's exit criterion is wrong and should be reworded, not quietly skipped.

Do not cut: data safety, wall tracing, explored fog's *absence honesty* (reject the mode rather than fake it), the HP path.

## Calendar honesty

The architecture document says Phase 1 is "6–8 wks solo, AI-leveraged". With waves 0–7 as scoped above, that is optimistic by a factor of about two for one person working evenings, and it is roughly right for one person full-time. The estimate to distrust is the lighting wave; it is the one with genuine unknowns, and soft penumbra that reads as "Foundry-quality" is a look that takes iteration, not a checkbox.
