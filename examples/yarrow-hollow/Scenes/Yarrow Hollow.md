---
type: scene
id: yarrow-hollow
schema: 1
name: Yarrow Hollow
map: assets/maps/yarrow-hollow-map.png
map_size: [1120, 840]
grid:
  type: square
  cell: 70
  origin: [0, 0]
walls:
  - { a: [140, 140], b: [490, 140], kind: wall }
  - { a: [140, 140], b: [140, 490], kind: wall }
  - { a: [140, 490], b: [490, 490], kind: wall }
  - { a: [490, 140], b: [490, 350], kind: wall }
  - { a: [490, 420], b: [490, 490], kind: door, closed: true }
lights:
  - id: torch-door
    pos: [525, 385]
    cell_radius: 6
    color: "#ff9a3c"
    intensity: 0.85
    flicker: true
fog:
  mode: revealed
---
# Yarrow Hollow

Demo scene for the Phase 1 dev loop. The old ruin's east door is barred
from the inside — see the torch burning behind it.
