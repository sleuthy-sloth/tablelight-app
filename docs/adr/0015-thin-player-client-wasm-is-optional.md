# ADR 0015 — Thin player client; the wasm build is optional

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
The architecture claimed one `apply` runs natively, as wasm, and in tests. For online play that buys client-side prediction of latency players mostly do not feel, at the cost of a wasm toolchain, a parity suite, and a divergence-detection surface — plus a client that could apply hidden-state events.

## Decision
Players render what the host sends: a thin client with a sequence number. Divergence by construction is impossible; the state hash stays as a delivery diagnostic. `vtt-core` stays pure and `cargo check --target wasm32-unknown-unknown` guards that in CI, but no wasm player is built unless measurement shows players waiting on their own moves.

## Consequences
This amends ARCHITECTURE.md §0.3 ('one pure apply in three places' → 'one pure apply, one authority'). Hidden state never reaches a client that could act on it.
