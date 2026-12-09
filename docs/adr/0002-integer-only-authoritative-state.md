# ADR 0002 — Integer-only authoritative state

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
`state_hash` hashes `serde_json` output of `State`. Float formatting and fused operations can differ between native and wasm; one float would silently break peer hash comparisons (H5, R-9).

## Decision
Nothing in `State` may be a float. Continuous quantities use fixed-point integers if they ever enter state. Visibility polygons are f32 but stay outside `State` — they are derived, GM-computed, transmitted data.

## Consequences
Enforced by property test; a float entering state fails CI, not a session.
