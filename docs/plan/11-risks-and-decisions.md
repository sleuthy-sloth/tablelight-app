# 11 — Risks and Decisions

Two lists. The risk register covers what could go wrong. The decision list covers what the maintainer must choose, with a recommended default for each, so that work can proceed while the choice is still open. Decision IDs (D-n) are referenced from `03-defects.md`, `07-testing.md` and `08-ci-release.md`. Risk IDs (R-n) are referenced from `06-roadmap.md` and `10-community-launch.md`.

## Risk register

Likelihood and impact are each High, Medium or Low, judged from the source and the design documents. They are not measured.

| ID | Risk | L | I | Evidence | Mitigation | Owner-action |
|---|---|---|---|---|---|---|
| R-1 | Save-file loss or an unopenable campaign | High | Severe | D1 and D2 in `03-defects.md`: concurrent-write sequence duplication and torn-tail refusal are both present in the source | Wave 0 of `05-phase-1-worksheet.md`, before anything else | Make wave 0 the next block of work |
| R-2 | Scope creep, the top project risk | High | Severe | The design documents describe roughly a phase and a half more than the code; `ARCHITECTURE.md` lists the cut list and the project has already added to it in intent | Treat the Phase 1 cut list as a contract; reject out-of-phase issues with a link | Review every new issue against `06-roadmap.md` |
| R-3 | Lighting overruns and the product slips | Medium | High | Wave 4 has the most unknowns; soft penumbra is a visual target, not a checklist | Timebox wave 4; fall back to hard-edged light and ship the mask | Set the timebox before starting wave 4 |
| R-4 | Obsidian edits conflict with app writes, losing a user's notes | Medium | Severe | Wall tracing (wave 5) is the first feature that writes a human-owned file; `ARCHITECTURE.md` §2 states the rule but the code does not yet implement the conflict check | Atomic writes, mtime and hash check, side-by-side conflict dialog, never auto-overwrite | Implement the conflict check before wave 5 ships |
| R-5 | WebView platform drift on Linux and macOS | Medium | High | `ARCHITECTURE.md` §6 risk 5; Phase 2 depends on WebRTC in the webview | Test Linux GM builds early; keep render-core browser-pure so bugs reproduce in Chrome | Add the platform matrix in `08-ci-release.md` before Phase 2 |
| R-6 | `vtt-signal` abused once publicly deployed | Medium | Medium | No peer cap, idle timeout, size limit or rate limit (`01-current-state-audit.md`) | Add the limits in Phase 2; document self-hosting as the default; any public instance gets an abuse policy | Decide whether a public instance is offered (D-7 below) |
| R-7 | Single maintainer, bus factor of one | High | High | One author, four commits, `vtt-core` purity depends on review discipline | Write the ADRs; keep the purity rules in code (wasm check) so they do not depend on memory; accept contributions on the rails in `10-community-launch.md` | Recruit one reviewer for `vtt-core` before Phase 2 |
| R-8 | `serde_yaml` is archived upstream | Certain (already true) | Medium | `vtt-host/Cargo.toml` comment says so and records that no drop-in replacement was found as of 2026-12 | Keep the current version, isolate YAML behind `vault.rs`, and re-evaluate at each phase exit | Re-evaluate at Phase 2 exit; the isolation makes the swap contained |
| R-9 | `state_hash` desynchronises when a float enters `State` | Low now, High later | Severe | `03-defects` and `04-architecture-hardening` H5: correct today only because every field is an integer or string | Enforce integer-only state with a test; keep visibility outside `State` | Add the test in wave 0 or wave 1 |
| R-10 | Demo or example assets carry an unclear licence | Medium | Low | `tools/gen-example-assets.py` generates the art; its licence status is not stated in the repository | State the licence for generated assets in `docs/` and in `LICENSE` scope | Confirm before the first public release |
| R-11 | Design document overclaims, and contributors trust the wrong parts | High | Medium | Several numbers in `ARCHITECTURE.md` are estimates presented as facts; see `09-performance.md` on the 1 ms visibility claim, and `02-claim-vs-reality.md` on the contradicted rows | Mark design claims as target or measured; correct the visibility figure | Edit `ARCHITECTURE.md` when the benchmark runs |
| R-12 | The renderer is untested and regresses silently | High | Medium | Zero renderer tests; D8 and D9 are defects a first test would have caught | Pure-function tests now, Playwright smoke test with wave 3 | Add with wave 3 |
| R-13 | Platform signing and notarisation cost and effort | Certain | Medium | Gatekeeper blocks unsigned macOS builds | Budget for the certificates in Phase 4; document the workaround in the interim | Decide the release platforms before Phase 4 |
| R-14 | The launch happens before the demo is real | Medium | High | `10-community-launch.md` | Launch gate: five external testers pass the end-to-end check | Hold announcements until the gate passes |

## Decisions

Each decision has a recommended default. The default is what the plan assumes. The maintainer may choose differently, but must record the choice in `docs/adr/` so later work does not reopen it by accident.

### D-1. Which test and tooling dependencies to add

- **Options**: add `proptest` now; add a headless GL library; add Playwright.
- **Recommended default**: add `proptest` in wave 1 (property tests are the cheapest way to check determinism). Add Playwright in wave 3 (smoke test for the GM console). Defer the headless GL library until lighting lands, because only then does "does it look right" need automation.
- **Why it matters**: each is a new dependency with its own maintenance burden. The architecture's own rule is not to add a dependency without saying why.

### D-2. Actor and scene identity

- **Options**: (a) identity is the filename; (b) identity is the display name's slug, which is the current behaviour; (c) a required `id:` in frontmatter, unique within the vault.
- **Recommended default**: (c). Filename-as-identity breaks when a file is renamed in Finder. Display-name slugs break on any edit to the name. Only an explicit id survives both.
- **Cost of the default**: the example vault gains an `id:` line in each file. Trivial now, a migration after an alpha.
- **Linked**: `03-defects.md` D4, `04-architecture-hardening.md` H1.

### D-3. Journal location and rotation

- **Options**: one `session.ndjson` per campaign; one file per session with sequence numbers continuing across files; one file per session with independent sequences.
- **Recommended default**: one journal per campaign, `.vtt/session.ndjson`, for Phase 1. Rotation is deferred. If rotation is added later, the new file starts with a snapshot and the sequence continues from it, so replay never needs more than one file. Independent sequences across files are ruled out, because replay of a campaign would then depend on which file was opened.
- **Linked**: `03-defects.md` D20, `04-architecture-hardening.md` H2.

### D-4. Adding the wasm target to CI

- **Options**: add `wasm32-unknown-unknown` now and check `vtt-core` in CI; wait for Phase 2.
- **Recommended default**: add it now. It costs seconds and is the only automated check on the purity rule that makes Phase 2 possible.
- **Linked**: `04-architecture-hardening.md` H8, `08-ci-release.md`.

### D-5. Journal fsync policy

- **Options**: fsync every event before acknowledging it; fsync at snapshot boundaries only, as `journal.rs` currently documents; fsync on a timer.
- **Recommended default**: fsync every event before acknowledgement, which is what `api_event` already does. Correct the comment in `journal.rs`, which says the opposite. Revisit only if a measurement on the target SD-card hardware shows the cost is unacceptable; a torn write is worse than a slow token drop.
- **Linked**: `03-defects.md` D15.

### D-6. Who draws the dice seed

- **Options**: the client supplies the seed (current behaviour); the host draws it from the OS RNG when it accepts a roll intent.
- **Recommended default**: the host draws it. A client that chooses its own seed chooses its own outcome. Before peer-to-peer play, this is a correctness issue, not a preference.
- **Linked**: `03-defects.md` D13.

### D-7. Is a public signalling instance offered

- **Options**: self-hosting only; a reference deployment documented; a public instance run by the maintainer.
- **Recommended default**: self-hosting and a reference deployment for Phase 2. No public instance until the limits in R-6 exist and an abuse policy is written. The "no server" pitch is served by the GM's own machine; signalling is the one place a server appears, and it should be the user's choice.
- **Linked**: R-6, `08-ci-release.md`.

### D-8. Interactive doors in the journal, or in the file

- **Options**: door open or closed state is a journal event; it is a field in the scene file that the GM edits.
- **Recommended default**: a journal event. The scene file defines the door's starting state and the journal records changes during play. This matches the architecture's split: files define, the log records session state. A door toggled mid-session is session state.
- **Linked**: `04-architecture-hardening.md` H10, wave 4.

### D-9. Whether the player page is a second window or a browser page in Phase 1

- **Options**: second window of the GM app only; a browser page served by the GM machine on the LAN.
- **Recommended default**: second window only, in Phase 1. The browser page needs the wasm core and a data path, which is Phase 2. A second window meets the TV criterion and needs no new network surface.
- **Linked**: `06-roadmap.md` item 3, wave 7.

## Architecture Decision Records to write

These decisions already exist in the design documents, but not as records a future contributor will find. Write each as a short file in `docs/adr/`, linked from `ARCHITECTURE.md`.

| ADR | Decision | Source |
|---|---|---|
| 0001 | Event sourcing, not a CRDT | `ARCHITECTURE.md` §0 and §3 |
| 0002 | Integer-only authoritative state | `04-architecture-hardening.md` H5 |
| 0003 | Grid-snap token positions in Phase 1; new variants for free movement | `04-architecture-hardening.md` H4 |
| 0004 | Files define, journal records session state | `ARCHITECTURE.md` §2 |
| 0005 | Single writer for the journal | `04-architecture-hardening.md` H3 |
| 0006 | Player data is filtered, not dimmed | `04-architecture-hardening.md` H7 |
| 0007 | Actor identity is an explicit id | D-2 above |

## What this file does not decide

Whether the project should exist as a Tauri application at all, versus a PWA served from the GM's machine. The repository has chosen Tauri and the choice is reasonable. It is not reopened here, but the cost of the alternative is worth one sentence in the ADR for 0004 if the decision is ever questioned.

Whether the GM console and the player page should share a framework. The repository has chosen React for the GM console and vanilla TypeScript for the player page, on the grounds that the player page must stay under 150 KB gzipped. That is a sound reason, and it is recorded in the architecture.
