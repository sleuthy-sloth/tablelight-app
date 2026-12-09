# ADR 0004 — Files define; the journal records session state

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
The vault is Obsidian Markdown the human owns. The app must never fight the human for those files.

## Decision
Files are the source of truth for definitions (scenes, actors). The event log is the source of truth for session state (positions, fog, damage, door toggles). Render state composes both. The app writes human-owned files only through atomic writes with a since-last-read change check, never silently.

## Consequences
An Obsidian edit mid-session changes definitions without touching positions. Deleting a definition leaves its events inert until the scanner resolves them.
