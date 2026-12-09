# ADR 0013 — The TV view is a second window of the GM process in Phase 1

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
A browser page served over LAN is a network surface; a second window meets the Phase 1 exit criterion with none.

## Decision
Phase 1's player view is an in-process second window whose data passes through the same host-side filter remote players will use (ViewFeed, 15-online-play). A LAN browser client is Phase 2's first transport.

## Consequences
The LAN listener, when it exists, serves only `assets/`, requires a session token, and is off unless in use.
