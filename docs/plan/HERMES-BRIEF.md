# Brief for Hermes: Gridloom

Read this first. It tells you what to build, in what order, and what not to touch. The other files in this folder are the reasoning and the detail; this file is the instruction.

## What you are working on

Gridloom is a local-first virtual tabletop: the GM runs a desktop app, the campaign is a folder of Obsidian-compatible Markdown, and players join by link. Repository: `https://github.com/sleuthy-sloth/gridloom`, MIT, pre-alpha, 4 commits, tree `6857a2d`.

Read the repository's own `docs/ARCHITECTURE.md` before anything else. It is the design of record. The files in this folder assess the code against that design; where this folder and `ARCHITECTURE.md` disagree, this folder's later files (12 to 15) win, and the reason is given in each.

## The goal

Phase 1 exit criterion, as the repository already states it: **a real session runs on one screen or a TV, and survives a power cut.**

Online play is also a hard requirement, scheduled as Phase 2 but part of v1. Do not treat remote play as out of scope. Do not build it before Phase 1's foundations (wave 0 and wave 1) are done, because it depends on them.

## Rules that override everything else

1. **Do not break the purity of `vtt-core`.** No IO, no clock, no threads, no filesystem inside `crates/vtt-core`. Every new event, every new rule lives there or is rejected.
2. **The journal is the save file.** Never write to `.vtt/` in a way that could corrupt it. Every write goes through the single writer (wave 0).
3. **Never silently overwrite a file the user owns.** Files in the vault are the user's. Any write to them is atomic (temp file, then rename) and checks the file has not changed since it was read.
4. **Do not add a dependency without saying why.** Each new crate or npm package goes in your report with its purpose. Propose `proptest` (wave 1) and Playwright (wave 3) as the only two additions planned; anything else needs a reason.
5. **Filter on the host, never in the client.** Hidden tokens and unexplored fog must never be sent to a player's client. Dimming or hiding in the renderer is presentation, not security.
6. **Thin player client, not wasm.** Players render what the GM sends. Do not build a wasm build of `vtt-core` for players. Keep `vtt-core` wasm-checkable in CI as a guard only.
7. **Integer state.** Nothing that is hashed contains a float. Continuous visuals (token movement) are interpolated in the renderer.

## Build order

Work in this order. Each wave has a done-condition; do not start a wave until the one before it is done, except where a wave says otherwise. Full task lists are in `05-phase-1-worksheet.md`.

**Wave 0. Stop the save file from breaking.** Read `03-defects.md` D1 to D4 and `04-architecture-hardening.md` H1, H3, H6.
- One writer for the journal; sequence numbers assigned under the lock (D1).
- Recover a torn final line on open, keep a backup, report it (D2).
- Atomic snapshot writes (D3).
- Require an explicit `id:` in frontmatter; stop deriving identity from the display name (D4, H1).
- Reject unknown `schema:` values; default a missing one to 1 with a warning (D12, H6).
- Done when: a concurrent-write test leaves a clean contiguous log; a torn-tail fixture opens with a backup; renaming `name:` leaves tokens resolving; `schema: 2` is rejected naming the file.

**Wave 1. Make `vtt-host` able to open a campaign.** Read `04-architecture-hardening.md` H2, `03-defects.md` D5, D6, D14.
- Move the harness functions out of `vtt-dev` into `vtt-host`: vault scan, path guard, journal discovery, scene resolution.
- Keep per-file parse errors in the index instead of discarding them.
- Emit `DefinitionInvalid` and `DefinitionRemoved` watcher events.
- Validate at the host boundary: actor exists, cell is inside the map.
- Done when: `vtt-host` returns a scene, its actors and the live state from one folder, with errors listed rather than thrown; deleting a scene removes it from the index.

**Wave 2. Remove the O(history) path.** Read `09-performance.md` item 1.
- Serve reads from in-memory state. Load the newest snapshot on open and replay only what follows it. Retire the 2.5 s poll once the watcher is wired (D7).
- Done when: opening a 10,000-event journal does not replay all 10,000 (assert with a counter).

**Wave 3. Make the renderer correct.** Read `03-defects.md` D8, D9, D16.
- Refresh grid uniforms when grid config changes. Correct the anchor for Large and bigger tokens.
- Rebuild fog only when its inputs change. Render on dirty. Handle WebGL context loss.
- Done when: a Large token dropped in place does not move; a forced context loss recovers.

**Wave 4. The differentiator: soft light and explored fog.** Read `ARCHITECTURE.md` §4 and `05-phase-1-worksheet.md` wave 4.
- Radial shadow maps per light; closed doors block light, open doors and windows do not (D10).
- Persistent explored mask in `assets/derived/`. Until it exists, reject `fog.mode: explored` at validation rather than rendering it as `revealed` (D11).
- Timebox this wave. If soft edges slip, ship hard-edged light and keep the mask.

**Wave 5. Wall tracing.** This is the first feature that writes a file the user owns, so the rule 3 write path must be in place before it ships.

**Wave 6. Run a fight.** HP events, a dice expression parser, a roll log. The host draws the dice seed, not the client (D13).

**Wave 7. The room sees it.** A second window showing the player view. Read `15-online-play.md`, section "One view feed, three observers": the TV is a client of the same feed that remote players will later use, so build the filtering on the host now.

**Then, in this order (Phase 2, part of v1):**
1. Permissions and identity (`15-online-play.md`, the permission table). Required before any remote connection.
2. The view feed over the LAN as a browser client. Proves filtering with no NAT involved.
3. Harden `vtt-signal`: peer cap, idle timeout, message size, logging (`11-risks-decisions.md` R-6).
4. WebRTC, STUN, TURN as fallback, and the connection-failure screen (`15-online-play.md`, connection experience).
5. The asset pipeline: WebP, preview first, chunked transfer, IndexedDB cache.
6. Late join, reconnect and presence.
7. `vision: per-token` for remote players in different rooms (`15-online-play.md`, fog section).
8. Only then, measure whether players wait on their own token moves. If they do, revisit the wasm client. Not before.

## What not to build

The cut list is in `06-roadmap.md` and `12-product-elevation.md`. In short: no hex grids, no audio, no character sheet UI, no drawing tools, no 3D dice, no rules automation, no compendium, no marketplace, no accounts, no voice or video, no mobile app, no Foundry or Owlbear import in Phase 1. If a task seems to need one of these, stop and ask.

## Definition of done for the whole set

The end-to-end check in `05-phase-1-worksheet.md`, run on a machine other than the developer's, from a clean clone, following only the README. Any step that needs a command not in the README is a defect in the README.

## How to report back

After each wave: what changed, which files, which tests were added, and what you could not verify. Do not claim a test passed unless it ran. The repository's CI is the only place the code is built and tested (`.github/workflows/ci.yml`); say so when you rely on it.

## Decisions you must not make alone

These are listed with recommended defaults in `11-risks-decisions.md`. Use the default, record it in `docs/adr/`, and flag it in your report:

- D-2: actor identity (default: explicit `id:`).
- D-3: journal rotation (default: one journal per campaign).
- D-5: fsync policy (default: fsync every event before acknowledging).
- D-6: who draws the dice seed (default: the host).
- D-7: whether a public signalling instance is offered (default: no; self-host).
- D-8: doors live in the journal, not the file (default: journal).
- D-9: TV view is a second window in Phase 1 (default: yes).

If you find something the design does not cover, do not invent a large answer. Write the smallest option that works, record it as a question in `11-risks-decisions.md`, and continue.

## Files in this folder, and what each is for

| File | Read it when |
|---|---|
| `README.md` | First, for the index |
| `HERMES-BRIEF.md` | This file |
| `00-executive-assessment.md` | To understand the overall verdict |
| `01-current-state-audit.md` | To see what exists in the repository now |
| `02-claim-vs-reality.md` | To see where the design and the code disagree |
| `03-defects.md` | Before touching any code in the wave it names |
| `04-architecture-hardening.md` | Before changing any shape a file, event or crate boundary takes |
| `05-phase-1-worksheet.md` | The task list for waves 0 to 7 and the end-to-end check |
| `06-roadmap.md` | Phase order and the cut list |
| `07-testing.md` | Which tests to write, and their shape |
| `08-ci-release.md` | CI changes and release mechanics |
| `09-performance.md` | Budgets. The numbers there are estimates until the first benchmark runs |
| `10-community-launch.md` | Only for the documentation list and contribution rails |
| `11-risks-decisions.md` | The decisions list and the risk register |
| `12-product-elevation.md` | Why the room comes first, and the upgrades that make it a product |
| `13-session-design.md` | Interaction and polish requirements |
| `14-naming.md` | Naming. Do not rename anything without the maintainer's decision |
| `15-online-play.md` | Remote and hybrid play. Authoritative for anything online |

## Known gaps in this plan

- Nothing has been executed. There was no shell available when this was written, so every claim about behaviour is from reading source. Verify with a run before relying on any performance number.
- Trademark and domain for any new product name are unchecked.
- The public-signalling decision is open.
- The claim that in-person play is underserved is an inference, not measured.
