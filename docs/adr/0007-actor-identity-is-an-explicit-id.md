# ADR 0007 — Actor and scene identity is an explicit `id:`

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Identity derived from a display name changes when the GM edits a name in Obsidian, orphaning every historical event (D4). Filename-as-identity breaks on file renames.

## Decision
Every definition requires an `id:` in frontmatter: lowercase letters, digits and dashes, unique within the vault. `name:` is display-only. The journal stores ids only. The example vault carries ids.

## Consequences
A display-name rename is safe forever. Uniqueness is enforced by the vault scan (wave 1); until then duplicate ids warn. Pre-alpha migration: three example files gained one line each.
