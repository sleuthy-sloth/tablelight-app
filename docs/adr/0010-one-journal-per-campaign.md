# ADR 0010 — One journal per campaign; rotation deferred

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Sequence numbers must never depend on which file was opened, or replay of a campaign becomes ambiguous (D20).

## Decision
One `session.ndjson` per campaign for Phase 1. If rotation is added later, a new file starts with a snapshot and continues the sequence; per-file independent numbering is ruled out.

## Consequences
`find_journal` is a temporary resolution rule until the vault scan owns it (wave 1).
