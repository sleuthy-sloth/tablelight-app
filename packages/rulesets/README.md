# Rulesets

Data, not code. A ruleset is a YAML file that tells the engine how to
validate and render the opaque `system:` block on Actor files, and how to
turn sheet state into dice expressions.

The engine itself only ever reads the small `core` block (hp, ac, speed,
vision, token image) — everything system-specific is the ruleset package's
problem. That is the whole system-agnosticism strategy: not a universal
schema, a tiny engine core plus payloads that belong to their ruleset.

First package: `dnd5e-2024.yaml` (the locked Phase 1 decision).
Target second: `pf2e.yaml` — Phase 3's exit criterion is that PF2e drops in
as data with zero engine changes.
