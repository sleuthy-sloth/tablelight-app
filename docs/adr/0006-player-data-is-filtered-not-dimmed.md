# ADR 0006 — Player data is filtered, not dimmed

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Opacity and CSS are presentation, not security. A DevTools inspection must reveal nothing the player must not see.

## Decision
Hidden tokens, unexplored fog, GM-only pins and GM notes are removed on the host before any player-role view receives them. The GM console dims (35%) for its own convenience; that mechanism never guards player data.

## Consequences
A test asserts a player feed contains no hidden entry. The TV view and remote players share the same filtered feed shape.
