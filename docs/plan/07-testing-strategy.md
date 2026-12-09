# 07 — Testing Strategy

The current tests are good and the gap is not quality, it is *kind*: 39 unit tests, 0 integration tests, 0 property tests, 0 benchmarks, 0 renderer tests, 0 wasm-parity tests.

The single most important missing test in the repository is the one the architecture document says must exist and does not: **a randomly generated event sequence producing the same state hash under two independent interpreters.** Until that test exists, the entire sync design of Phase 2 is an assertion.

## The test pyramid, adjusted for what this project actually risks

| Kind | What it buys | Where |
|---|---|---|
| Unit (have 39, keep growing) | Parser, classifier, dice, visibility maths, path guard | In-module `#[cfg(test)]` |
| Golden corpus | Vault compatibility; the thing that must never regress | `tests/fixtures/` |
| Property | Determinism, apply totality, visibility invariants | `vtt-core/tests/` |
| Crash and concurrency | Save-file durability | `vtt-host/tests/` |
| Integration | Host open → route → response | `vtt-dev/tests/` or `vtt-host/tests/` |
| Wasm parity | Optional; only if a wasm player client is built | `tests/parity` |
| Renderer | Grid, tokens, fog geometry | `render-core` with a headless GL |
| Manual session script | The thing users feel | `docs/TESTING.md` |

## 1. The golden corpus

The highest-value test asset in this project is a folder of vault files that must always parse to the same thing. It is the compatibility contract with Obsidian users.

`crates/vtt-host/tests/fixtures/`:

- The documented scene and actor, verbatim from `ARCHITECTURE.md` §2.
- `yarrow-hollow` as checked in.
- **Torture cases**: CRLF, BOM, no trailing newline, frontmatter-only file, `---` inside a code fence in the body, unicode filenames, a scene with zero walls, a light at intensity 0, a `name:` containing a colon, deeply nested `system:` blocks, frontmatter keys the engine does not know, a file where `type:` comes after the block.
- **Failure cases**, each asserting the error message names the file: missing `core`, `cell: not_a_number`, unclosed `[`, duplicate light ids, `explored` without a mask, `schema: 2`.

Each fixture gets a checked-in expected outcome. When the format changes, the corpus diff is the review artefact.

**Test**: `golden_corpus_parses_to_expected()` walking the directory against `.json` expectations.

## 2. Property tests

These need a new dev-dependency (`proptest` or `quickcheck`). Flagged as D-1 in `11-risks-decisions.md` because it adds a crate.

| Property | Statement |
|---|---|
| Determinism | For any event sequence, two fresh `State`s produce equal `state_hash`. |
| Apply totality | `apply` either mutates or errors; it never leaves a state that a second `apply` of the same event behaves differently on. |
| No partial mutation | After an `Err`, the state hash is unchanged from before the call. (Currently true by reading; untested.) |
| Dice range | For any `sides ≥ 2` and `count`, every die is in `1..=sides`. |
| Dice seed sensitivity | Different seeds produce different sequences (statistically, with a fixed sample). |
| Hash sensitivity | Changing any single field changes the hash. |
| Integer-only state | A fully populated `State` serialises with no float notation. |
| Visibility containment | Every polygon point is within the radius of its light. |
| Visibility occlusion | No polygon point is behind a wall that blocks it from the light. |

The `no partial mutation` property is the one to write first; it is the invariant `journal.rs` depends on when it says "apply before write".

## 3. Crash and concurrency (the save file)

The tests that would have caught D1, D2 and D3.

- **Concurrent writers**: N threads appending through the single-writer session; assert contiguous seqs and a matching hash after replay.
- **Torn tail**: append N good lines plus a fragment with no newline; open; assert N applied, a backup file exists, and a following append is clean.
- **Truncated mid-file**: assert refusal, naming the line.
- **Snapshot crash**: simulate by writing to the temp path and killing before rename; assert the next open ignores the temp and uses the previous snapshot.
- **Snapshot/corpus mismatch**: a snapshot whose hash does not match its seq is ignored, not trusted.
- **Replay is streaming**: a 100k-line journal replays without loading the file whole (assert peak via a bounded reader, or at minimum that replay works with a file larger than available RAM is impractical — assert the reader is incremental by construction and test with a `Read` that panics on `read_to_end`).
- **Fuzz the journal**: `cargo-fuzz` over `replay`, asserting it never panics — only returns `CorruptJournal`. A panic in replay is a crash on startup for a user, which is the worst place to have one.

## 4. Integration: host open to HTTP response

`tower::ServiceExt::oneshot` drives the router without a socket.

- Open a fixture vault → `/api/actors` returns exactly the actors, ids from frontmatter.
- Post a `token_moved` → 200 with seq and hash → `/api/state` reflects it.
- Post a `token_moved` for an unknown token → 422, journal length unchanged.
- Post an event with an actor not in the vault → 422 (after D14).
- Path traversal on `/vault/` → 404 for each of the `resolve_safe` cases, at the route level, not only the function level.
- Edit an actor file → within debounce + margin, `/api/actors` returns the new AC (this is D7's test, and it is the README's headline promise).

## 5. Wasm parity (optional: only if a wasm player client is built; see `15-online-play.md`)

- Build `vtt-core` for `wasm32-unknown-unknown`.
- Generate M random event sequences with a fixed seed.
- Apply natively and in a node harness; compare `state_hash` for each.
- Run in CI on every push. When it fails, the failure is a desync in production.

The cheap precursor, available now: `cargo check -p vtt-core --target wasm32-unknown-unknown` in CI. It catches an accidental `std::fs`, `std::time` or `std::thread` the day it is added.

## 6. Renderer

`render-core` currently has no tests, and the defects found there (D8, D9) are exactly what a first test would catch.

Options, cheapest first:

1. **Pure functions out of the renderer.** `worldAt`, `tokenWorldPos`, cell-from-world and world-from-cell are pure arithmetic. Extract them to a module with no THREE dependency and unit-test them over a grid of cases including every token size. This catches D9 for the cost of a refactor.
2. **Headless GL snapshot.** `headless-gl` or a Playwright-driven page rendering a fixed scene, compared against a checked-in PNG with a tolerance. Catches grid misalignment, fog punches, layer order. Adds a heavy dev-dependency; flag it as D-1.
3. **Playwright smoke test** in CI on the GM app with the dev server: page loads, canvas is non-blank, drag a token, journal grows. Cheap, and it would have caught "vtt-dev not reachable" before a user does.

Recommendation: do (1) now, (3) with wave 3, and (2) only when lighting lands, because lighting is the one thing where "does it look right" is the requirement and arithmetic tests cannot see it.

## 7. The manual session script

Some things cannot be automated cheaply and should be a written script run before each release. Keep it in `docs/TESTING.md` and keep it short.

The ten steps in `05-phase-1-worksheet.md` under "The end-to-end check" are that script. Add one more for each phase: for Phase 2, "two machines, two networks, pull the wifi on the player, confirm they rejoin and their state hash matches".

## 8. CI gating

What must block a merge:

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo check -p vtt-core --target wasm32-unknown-unknown`
- `pnpm -r typecheck && pnpm -r build`
- The golden corpus

What should warn but not block: coverage, bundle size, benchmark regression. See `08-ci-release.md`.

## 9. Coverage, honestly

Do not chase a number. The three places where coverage matters and a percentage hides it:

- Every `ApplyError` variant has a test that produces it. (Two of four do not today.)
- Every `HostError` variant has a test that produces it.
- Every user-visible error message is asserted for the file name it contains, because "compiler-style errors" is a product promise and a message without context is the failure.

Everything else can be covered by the corpus and the property tests.
