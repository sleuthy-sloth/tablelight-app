# ADR 0005 — A single writer owns the journal

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Concurrent writers replaying the log can both assign the same sequence number, corrupting the save file (D1). Snapshots and cheap reads need one owner of the write path.

## Decision
All journal writes go through one writer for the process lifetime; sequence numbers are assigned inside it. Reads serve in-memory state once snapshots land (wave 2). The journal file itself is never rewritten, except torn-tail recovery (D2), which keeps a backup first.

## Consequences
A concurrent-write stress test proves contiguous sequence numbers. O(history) replay disappears in wave 2.
