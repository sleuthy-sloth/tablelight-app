# Gridloom: Development and Improvement Plan

> **Note (2026-12-09):** the project was renamed to **Tablelight** after this set was written. "Gridloom" below refers to the same codebase at tree `6857a2d`; the repository now lives at `sleuthy-sloth/tablelight-app`.

Status: v1.0 of the planning set. Gridloom already exists — this set is a gap analysis and work plan for a pre-alpha repository, not a greenfield blueprint.

Verified against `sleuthy-sloth/gridloom` at tree `6857a2d`, `main`, 4 commits, MIT. Every claim about the code in this set was read from source, not inferred from the README. Nothing was executed: there is no shell in this environment, so all statements about *behaviour* are static reading, and are marked as such.

## How to read this set

| File | Purpose |
|---|---|
| [00-executive-assessment.md](00-executive-assessment.md) | The verdict in one page: what is genuinely good, what is at risk, the strategic recommendation |
| [01-current-state-audit.md](01-current-state-audit.md) | Verified inventory — every crate and package, what works, what is a stub, what is absent |
| [02-claim-vs-reality.md](02-claim-vs-reality.md) | Claim-by-claim gap table: what the README and architecture promise, what the code does |
| [03-defects.md](03-defects.md) | Prioritised defect list, data-safety first, each with mechanism, consequence and fix |
| [04-architecture-hardening.md](04-architecture-hardening.md) | The five structural decisions that are cheap to change today and expensive after alpha |
| [05-phase-1-worksheet.md](05-phase-1-worksheet.md) | The ordered task list to reach the Phase 1 exit criterion, in waves with done-conditions |
| [06-roadmap.md](06-roadmap.md) | Revised phases, the real critical path, and what to cut |
| [07-testing.md](07-testing.md) | Test strategy: golden corpus, property tests, wasm parity, platform matrix, renderer tests |
| [08-ci-release.md](08-ci-release.md) | CI hardening, dependency policy, packaging, signing, auto-update, versioning |
| [09-performance.md](09-performance.md) | Performance budgets and the five known hot spots, with measured-order-of-magnitude estimates |
| [10-community-launch.md](10-community-launch.md) | Docs to write, contribution rails, release cadence, where the audience is, what the demo must show |
| [11-risks-decisions.md](11-risks-decisions.md) | Risk register, ADR list, unresolved decisions with recommended defaults |
| [12-product-elevation.md](12-product-elevation.md) | The reframe to a table console, ten upgrades that make it a product, the anti-scope list |
| [13-session-design.md](13-session-design.md) | The arc of a session, latency budgets as UX, first-run spec, the polish checklist |
| [14-naming.md](14-naming.md) | Why Gridloom is weak, what is already taken, the shortlist, the tagline |
| [15-online-play.md](15-online-play.md) | Remote and hybrid play as a requirement: per-observer vision, thin client, permissions, transport, connection UX |

Files 00–11 make the project work. Files 12–15 are about making it a product someone chooses, about the name, and about online play. They share one thesis: **the room is where the product becomes excellent first, but it is capable of all three arrangements — in a room, hybrid, and fully remote.** The console framing decides sequencing, not capability. `15-online-play.md` is the answer for anyone who reads the earlier files as arguing the product should be offline-only; it should not, and it is not.

## The ten statements that shape everything else

1. **The foundations are better than the product.** The purity discipline in `vtt-core`, the `apply` contract, rejection-sampled seeded dice, the content-hash watcher filter, the traversal guard, and the compiler-style parse errors are all above the bar for a pre-alpha. The rendered product still cannot show a fight.
2. **Three defects can destroy a campaign's save file today.** A duplicate-sequence race in the dev write loop, an unrecoverable torn-write path, and an identity model keyed on a display name. All three are fixed by "fix before alpha", not "fix later".
3. **The most load-bearing technical claim is unenforced.** "Players run the same `apply` as wasm" has no `crate-type`, no wasm builder, no wasm CI job, and no parity test. Today it is a sentence in a design document.
4. **`vtt-dev` has quietly become the application.** Vault walking, actor identity, journal discovery and path safety all live in a throwaway binary. The Tauri shell will either duplicate them or stall on promoting them.
5. **The differentiated features are the missing ones.** Soft dynamic lighting, persistent explored fog, wall tracing, doors, P2P: absent. What exists — the event core, the parser, a map/grid/token renderer — is the part every competitor already has.
6. **Every journal operation is O(entire history).** Replay runs on every poll and on every write. This stops being theoretical within one real session.
7. **The state model has one real gap and one decision to record.** There are no HP or damage events, so a fight cannot be run; that is Phase 1 work. Token positions are integer cells, which is correct for the locked "grid-snap only" Phase 1 scope, but the decision needs writing down so nobody assumes free movement is coming for free.
8. **`state_hash` will desynchronise the day a float enters `State`.** The determinism guarantee rests on `serde_json` and on nothing entering state that is not an integer. That needs to be an enforced rule, not a hope.
9. **Scope discipline is the top project risk, not any technical unknown.** The design documents are far ahead of the code. The Phase 1 cut list exists and should be treated as a contract with teeth.
10. **The audience exists and is underserved.** "Obsidian campaign vault, Obsidian-editable mid-session, no server" is a real, unoccupied position. The launch asset is a 40-second video of an Obsidian edit changing the live table, not a feature list.

## Assumption stated up front

The goal is the exit criterion the repository already set for itself: **a real session runs on one screen or a TV.** Everything in `05-phase-1-worksheet.md` is ordered to reach that, and everything that does not serve it is pushed to `06-roadmap.md` later phases. If the actual goal is instead "a public alpha with a landing page", the ordering changes in one way: the schema decisions in `04-architecture-hardening.md` move ahead of nearly everything else, because they are the only items on the list that get more expensive with every day they wait.
