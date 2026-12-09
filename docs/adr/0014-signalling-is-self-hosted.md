# ADR 0014 — No public signalling instance until limits exist

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
`vtt-signal` has no peer cap, idle timeout, size limit or rate limit today (R-6). A free public relay is a gift to whoever wants to fill the VPS.

## Decision
Self-hosting is the supported path; a reference deployment (Dockerfile + compose + tailscale funnel docs) ships before Phase 2 ends. A maintainer-run public instance is decided only after limits and an abuse policy exist.

## Consequences
The homelab signalling story stays literally true to the 'no server' pitch: the user's machine serves the handshake for the few seconds it takes.
