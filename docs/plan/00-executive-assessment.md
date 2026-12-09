# 00 — Executive Assessment

## What Gridloom is

A local-first virtual tabletop. The GM runs a desktop app; the campaign is a folder of Obsidian-compatible Markdown; players open a link. No cloud, no subscription, no Docker, no port forwarding. The positioning sentence in the README is unusually well chosen: *Owlbear Rodeo's frictionlessness, Obsidian's plain-text ownership, Foundry's lighting polish, in one app.* Those are three real, separately-validated desires that have never shipped together.

## The honest state

Pre-alpha, 4 commits, one author, 0 stars. About 75 KB of Rust across four crates and about 24 KB of TypeScript source across four packages and two apps.

Working and tested: an event-sourced state machine with a pure `apply`, seeded dice, campaign definition types with structural validation, frontmatter parsing with compiler-style errors, an append-only NDJSON journal with replay and corruption detection, a debounced vault watcher with a content-hash no-op filter, CPU visibility polygons, a signalling relay, a dev HTTP harness, and a Three.js renderer with a map, a shader-drawn grid, tokens, fog-by-polygon, and cursor-anchored zoom.

Not working, or not present: the desktop shell, the wasm build, the asset pipeline, the dice *parser*, soft dynamic lighting, the persistent explored fog mask, wall tracing, doors, HP, initiative, the character sheet, the player page, P2P, typed IPC, snapshot integration, and the vault scanner that a real app needs to open a folder.

## What is genuinely good, and should not be refactored away

The discipline is above the norm for a pre-alpha and it is the reason this project is worth a plan rather than a rewrite:

- **`apply(state, event)` is a genuinely pure, total function.** No clock, no IO, no randomness that is not seed-derived. The doc comment at the top of `vtt-core/src/lib.rs` states the three rules and the code actually obeys them.
- **Dice are seeded, not stored, and rejected-sample to avoid modulo bias.** `roll_dice` computes `u32::MAX / sides * sides` and discards the tail. That is the detail most projects get wrong, and it is correct here with a range assertion test.
- **The journal validates before it writes.** `Journal::append` applies the event first, so an event any peer would reject never reaches the disk. There is a test asserting the file length is unchanged after a rejected append.
- **The watcher's content-hash filter is the right loop-killer**, and it is implemented at the right layer — after classification, before event emission, with a test that an identical rewrite emits nothing.
- **`resolve_safe` rejects every non-normal path component** and is unit-tested against `..`, absolute paths and the empty string. The traversal guard is real.
- **Parse errors read like a compiler**, naming the file and the problem. Frontmatter splitting deliberately mirrors Obsidian's behaviour including CRLF handling and BOM stripping, with the naive `---` on its own line rule. That is the right compatibility target.
- **The tests are behavioural and well-named** — 39 of them, all in-module, all asserting something a user would care about. `corrupt_journals_are_detected`, `doorway_lets_light_through`, `assets_hash_derived_is_silent`. This is a better ratio of intent to test than most projects ten times the size.

None of that should be rewritten. The plan below builds on it.

## The three things that make this fail

**1. Data safety.** There is a duplicate-sequence race in the write loop that permanently corrupts the journal, an unrecoverable torn-write path that leaves the campaign unopenable after a power cut, and an identity model that keys every historical event on a slugified display name. A local-first app whose entire pitch is "your campaign is files you own" cannot ship a save file that bricks. These are small fixes and they come first.

**2. `vtt-dev` is load-bearing and labelled temporary.** Vault walking (`collect_markdown`), identity (`slugify`), journal discovery (`find_journal`), scene resolution (`find_scene`) and path safety (`resolve_safe`) all live in the harness that the README explicitly calls throwaway. Either they move into `vtt-host` before the Tauri shell lands, or the shell re-implements them and the two drift — and one of them will be the one with the security fix.

**3. The design is ahead of the code by roughly a phase and a half.** `ARCHITECTURE.md` is 18.7 KB of confident, specific, well-reasoned design covering lighting algorithms, asset chunk sizes, backpressure thresholds, NAT traversal economics and phased roadmaps. It is good. It is also an obligation list that the repository currently meets at maybe 30%. That is not a criticism of the design; it is a warning about what the design costs. The mitigation is not to write less — it is to keep one exit criterion in front of everything and let the rest of the document stay aspiration.

## The strategic recommendation

**Spend the next block of work on three things only: make the save file unbreakable, promote the harness into the host, and close the schema decisions. Then go straight at the Phase 1 exit criterion — dynamic lighting — because that is the only feature on the list that cannot be copied in a weekend.**

Concretely, in order:

1. The data-safety defects (`03-defects.md` D1–D4).
2. The identity model and the position decision (`04-architecture-hardening.md` H1, H4).
3. Snapshot compaction and streaming replay, so the journal stops being O(n) on every touch.
4. Promote the harness functions into `vtt-host` and delete the duplicated path.
5. Soft dynamic lighting + persistent explored fog + wall tracing. This is the product.
6. HP and the dice parser and a roll log, so a session can actually be run.

Everything else — wasm, P2P, sheets, audio, hex, imports, AI — waits. The roadmap in `06-roadmap.md` says so explicitly, and the single most valuable artefact in this plan set may be the paragraph naming the things that get cut.

## What "done" looks like for this plan set

A GM opens the app, points it at a vault folder, picks the scene, and runs a three-hour fight on a TV: tokens move, the wall-tool built the room in two minutes, the torch casts a soft shadow that stops at the closed door, the fog remembers where the party has been, damage lands on a token, and a d20 rolls and appears in a log. Then they close the app, open the folder in Obsidian, change an NPC's AC, and see it reflected when they reopen. No server was configured. That is Phase 1, and it is a product.
