# ADR 0017 — The file format is a public API, versioned and enforced

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Files live in people's Obsidian vaults and outlive the app (D12). A silent default on an unknown version would parse future files by accident or fail with a serde stack trace.

## Decision
Every definition carries `schema:`; a missing one defaults to 1, a newer one is rejected with the file name and the supported range. A migration table exists from wave 1 so format changes are additive and announced in release notes.

## Consequences
A `schema: 2` file is refused with a compiler-style message today; when v2 exists, the migration registry translates it.
