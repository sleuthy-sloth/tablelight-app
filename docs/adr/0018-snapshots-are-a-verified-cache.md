# ADR 0018 — Snapshots are a verified cache, not a save file

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Wave 2 needs cheap opens (H3): a long campaign journal replayed in full on every launch is the slow path. A snapshot is the obvious fix, but a snapshot that silently claims a state the journal does not back is exactly the class of lie this project refuses — the save file must stay the journal (ADR 0001, ADR 0010).

## Decision
Every 500th event the single writer (`Session::append`) snapshots atomically beside the journal (D-3's fixed place). A snapshot carries `seq`, the state, and a **blake3 digest of the journal bytes covering envelopes `0..seq`**. On open, the digest is verified against a prefix of the log before the snapshot is trusted: the prefix must be present, and a line at `seq` must exist (or the log must end exactly there). A snapshot that fails verification — a rolled-back journal, a replaced file, a corrupt snapshot — is discarded and the log replays in full. The journal is never truncated; rewind-to-seq and the snapshot are never in conflict.

## Consequences
Opens read and hash the journal but skip `apply` for the prefix — the expensive part is what's saved, not the read. A stale snapshot costs one failed verification, never correctness. Snapshot format is internal and versionless in practice: a snapshot that fails to load is treated as absent and rebuilt at the next boundary.
