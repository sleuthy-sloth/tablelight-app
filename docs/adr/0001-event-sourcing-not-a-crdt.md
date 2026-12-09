# ADR 0001 — Event sourcing, not a CRDT

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
One GM authority, a handful of players, narrow intents. CRDTs buy convergence we do not need and cost the file-first model: their state is a binary update log, hostile to 'the campaign is your Markdown'.

## Decision
The journal is an append-only, deterministic event log applied by one pure `apply`. The GM resolves the rare conflict. Rewind-to-seq and late-join replay fall out of the same file.

## Consequences
The log is the save file, the undo system and the replay harness. Conflicts are GM-resolved, not merged.
