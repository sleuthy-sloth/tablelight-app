# ADR 0011 — Door state lives in the journal, not the scene file

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
A door toggled mid-session is session state; the scene file is a definition the human owns (ADR 0004).

## Decision
The scene file defines the door's kind and starting `closed:` state. Changes during play are journal events, so rewind and replay include them for free.

## Consequences
Interactive doors (wave 4+) need a `DoorToggled` event variant; additive, so no migration.
