# ADR 0003 — Grid-snap token positions; new event variants for anything else

**Status:** accepted · **Date:** 2026-12-09 · **Decided by:** maintainer (plan set files 00–15)

## Context
Phase 1 scope is square grids and grid-snap dragging. Smooth movement feels necessary online but is purely visual.

## Decision
`TokenMoved` carries integer cells. Interpolation between cell centres happens in the renderer, never in the model. Free movement, if ever a gameplay feature, arrives as a NEW event variant (`TokenMovedFree`) — changing an existing variant would break every journal written before it.

## Consequences
The state stays deterministic and small. The renderer owns pixels.
