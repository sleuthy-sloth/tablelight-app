# ADR 0012 — The host draws the dice seed

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
A client that supplies its own seed chooses its own outcome (D13). A u64 seed also loses precision above 2^53 in JavaScript.

## Decision
Roll events are submitted as intents; the host draws the seed from OS randomness when it accepts the intent. The seeded event is what enters the journal, so replay stays exact.

## Consequences
The roll UI (wave 6) posts intents, not seeds. Any JSON carrying a seed across a browser boundary uses a string or split halves.
