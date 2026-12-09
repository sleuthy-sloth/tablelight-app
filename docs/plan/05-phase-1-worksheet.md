# 05 — Phase 1 Worksheet

The target is the repository's own exit criterion: **a real session runs on one screen or a TV.** No multiplayer, no player browser, no server.

Waves are ordered. Each wave has a done-condition that can be checked by someone who did not write the code. Effort is in solo-evening units, assuming familiarity with the codebase; they are estimates, not commitments.

Two rules for the whole worksheet:

1. **A wave is not done until its tests exist.** Every wave names the test that proves it.
2. **Nothing from a later phase enters a wave.** If a wave grows a second purpose, split it.

---

## Wave 0 — Undo the three ways to lose a campaign

*Why first: everything else is optional if the save file can brick.*

| Task | Ref |
|---|---|
| Single writer for the journal; sequence assigned under it | D1 |
| Recover a torn tail on open, with a backup and a report | D2 |
| Atomic snapshot writes (temp, fsync, rename) | D3 |
| Require `id:` in frontmatter; stop slugging the display name | D4, H1 |
| Reject unknown `schema:` values; default missing to 1 | D12, H6 |

**Done when**: a concurrent-write stress test leaves a clean contiguous log; a torn-tail fixture opens with a backup; renaming a `name:` in the fixture vault leaves every token resolving; a `schema: 2` file is rejected with a message naming the file.

**Do not** build the vault scanner here. Wave 1.

---

## Wave 1 — Make `vtt-host` able to open a campaign

*Why: the app currently has no concept of "this campaign".*

| Task | Ref |
|---|---|
| `Vault::open(root)` + `Vault::scan()` returning a deterministic index | D5, H2 |
| Move `resolve_safe` → `Vault::resolve`, with its tests | H2 |
| Move `slugify`'s replacement (id from frontmatter) into host | D4 |
| One journal-location rule; `Campaign.md` names the default scene | D5, D20 |
| `Session` owns journal + state + snapshot policy | H3 |
| Keep per-file parse errors in the index instead of dropping them | D6 |
| `DefinitionInvalid` / `DefinitionRemoved` watcher events | D6 |
| Validation at the host boundary: actor exists, cell within the map | D14 |

**Done when**: `vtt-host` can be handed a folder and return a scene, its actors and the live state in one call, with parse errors listed rather than thrown; deleting a scene in the fixture vault removes it from the index on the next watcher batch.

---

## Wave 2 — Kill the O(history) path

*Why: `/api/state` replays the whole log on every poll.*

| Task | Ref |
|---|---|
| Reads served from in-memory state | H3 |
| Snapshot load on open, replay only from the snapshot's seq | H3 |
| Snapshot every 500 events and on scene change | H3 |
| Retire the 2.5 s poll in the GM app once the watcher is wired | D7 |

**Done when**: opening a 10,000-event journal does not replay 10,000 events (assert with a counter); a token drop costs the same at event 10 and event 10,000.

---

## Wave 3 — Make the renderer correct

*Why: cheap, and every later feature draws through it.*

| Task | Ref |
|---|---|
| Grid uniforms refresh when grid config changes | D8 |
| Correct anchor for tokens larger than medium | D9 |
| Rebuild fog only when fog inputs change; render on dirty | D16, `09` |
| Context-loss handler; `MAX_TEXTURE_SIZE` probe | `09` |
| Walls layer, debug lines only | `06` |
| `SceneStore` value equality on set | D16 |

**Done when**: a Large token dropped in place does not move; changing grid cell size live moves the grid; a forced `webglcontextlost` recovers and redraws without a reload.

---

## Wave 4 — The differentiator: light

*Why: this is the feature no competitor copies in a weekend.*

| Task | Ref |
|---|---|
| Radial shadow maps per light into a half-res R32F target | ARCH §4 |
| Penumbra softness from the light radius | ARCH §4 |
| Additive light composite over the map | ARCH §4 |
| Wall kinds govern light: closed door blocks, open door and window pass | D10 |
| Attached (torch-carrying) lights follow their token | `01` |
| Light intensity, colour and flicker from the scene file | defs |
| Fog composite: `map × light × currentVisibility` | ARCH §4 |
| Persistent explored mask (R8, per scene, in `assets/derived/`) | D11 |

**Done when**: the demo scene shows a torch casting a soft-edged shadow that stops at the barred door and spills through the doorway when the door is opened; walking a token down a corridor leaves the fog desaturated where it has already been; a frame holds its budget with 4 lights and 300 walls (`09-performance.md`).

**Watch**: this is the wave most likely to overrun. Timebox it. If soft edges slip, ship hard-edged light and keep the mask.

---

## Wave 5 — Wall tracing

*Why: the architecture calls it a must-have because every import depends on it. A GM will not hand-write 60 wall coordinates, and there is no Foundry import to lean on yet.*

| Task |
|---|
| Draw mode: click-drag segments, snap to grid corners |
| Kind picker: wall, door, window; toggle `closed` live |
| Write back to the scene file atomically (temp + rename), never silently overwrite |
| Undo within the tool |
| Reload through the watcher, proving the round trip |

**Done when**: a GM traces a four-wall room with one door in under two minutes, opens the door in the tool and sees light spill, then opens the same file in Obsidian and sees exactly those coordinates as YAML.

**Note**: this is the first feature that writes a file a human owns. The write path must go through the "never silently overwrite" rule in `04-architecture-hardening.md` and the conflict check from ARCH §2.

---

## Wave 6 — Run a fight

*Why: without this the app is a map viewer.*

| Task |
|---|
| `HpChanged { token, delta }` (or `HpSet`) event + state field, host-validated |
| Token context menu: damage, heal, hide, remove |
| HP visible on the token (bar or number) |
| Dice expression parser: `NdN+M`, advantage and disadvantage |
| Roll log panel, session-wide (state already keeps rolls) |
| Roll intent posted as an intent, seed drawn by the host | D13 |
| Condition chips on a token (data only, no rules) |

**Done when**: a GM marks a goblin for 7 damage, it dies at zero and is removed from the player view; `2d20kh1+5` rolls, shows the kept die, and appears in the log; the same journal replayed produces the same rolls.

---

## Wave 7 — The room sees it

*Why: the exit criterion says "on one screen or a TV", and that is a second window.*

| Task |
|---|
| Player-role view: same renderer, filtered data | H7 |
| Hidden tokens, GM notes and unrevealed fog absent from that data | H7 |
| Second window / second display from the GM app, no server, no signalling |
| Ping and a simple measurement while you are in it |
| Esc to blank the TV view quickly |

**Done when**: the GM runs the demo scene on a TV with hidden sentries genuinely absent from what the TV receives; a DevTools inspection of the TV window's state shows no hidden token; no network listener was opened.

---

## The end-to-end check

Run this before calling Phase 1 done, on a machine that is not the development machine:

1. Fresh clone, follow only the README.
2. Point the app at `examples/yarrow-hollow`.
3. Trace a room with the wall tool. Add a door.
4. Place four tokens. Hide one.
5. Open the door. Light spills. Close it. Light stops.
6. Walk a token down the corridor and back; the explored trail persists.
7. Roll initiative in the log. Damage a goblin to zero.
8. Put the TV view on the second display.
9. Alt-tab to Obsidian, change the goblin's AC, alt-tab back: it changed.
10. Pull the power. Reopen. Everything from step 6 is still there.

Any step that needs a terminal command not in the README is a defect in the README.
