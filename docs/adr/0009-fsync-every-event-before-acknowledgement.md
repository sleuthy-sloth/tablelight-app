# ADR 0009 — fsync every event before acknowledging it

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
A torn write can brick the journal (D2). A slow token drop is recoverable frustration; a corrupted save file is not.

## Decision
`Journal::append` fsyncs (`sync_data`) before returning. Callers may treat a returned sequence number as durable. The older 'fsync at snapshot boundaries' comment was wrong and is corrected.

## Consequences
On SD-card homelab hardware the per-event fsync is the cost to watch; revisit only with a measurement that shows human-noticeable latency (D-5 default).
