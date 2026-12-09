# 12 — Product Elevation

The engineering plan in this set (files 00–11) makes Gridloom *work*. This file is about making it a product someone chooses. They are different jobs, and the second one is currently the bigger gap: the design documents describe a good VTT, and a good VTT is not a reason to switch.

## The reframe, in one page

**Gridloom is not a virtual tabletop. It is a table console for groups who play in person.**

The GM's laptop sits behind the screen. The map goes on the TV. The campaign lives in the notes the GM already keeps in Obsidian. Players roll real dice, or the app rolls for them. No server, because the table is in the room.

This is not a marketing flourish. It is a change in what the product *is*, and it fixes four problems at once:

**1. It gives the project a segment it can be the best in.** "Better than Foundry" is unwinnable and invites a feature comparison you lose. "The best way to run an in-person game with a screen on the table" is winnable, small enough to own, and currently nobody's stated position. Owlbear is cloud-first and remote-shaped. Foundry is remote-first and hosting-shaped. Roll20 is a website. The in-person group today uses a laptop passed around, or a TV + a foundry map, or nothing.

**2. It makes the architecture a virtue rather than an apology.** Every awkward thing about local-first — no always-on host, NAT traversal, the GM's machine as authority — evaporates when the people are in the same room. "No server" stops being a limitation you explain and becomes the obvious right answer.

**3. It makes Phase 1 the product instead of a stepping stone.** The exit criterion already says "a real session runs on one screen or a TV." Under the VTT framing that is a stage on the way to the real thing, which is why the design has run a phase and a half ahead of the code. Under the console framing it *is* the thing, and P2P becomes an addition for the week someone is travelling.

**4. It changes what the remote story needs to be.** Online play is a hard requirement (see `15-online-play.md`), so this is not about dropping it. It is about *which table shape gets built and polished first*. The hybrid table — four people in a room and one on a laptop in another city — is the most common real case and the cheapest one to make good: one or two peers, low bandwidth, tolerant of jitter. Building the room case first means the first thing that works completely is the first thing most groups actually have, and remote play arrives on a foundation that already runs, rather than being the thing the whole architecture is waiting on.

The cost of the reframe is honesty about one thing: **the grid is not the product.** A table console is judged on whether the room can see what is happening, not on how many grid types it supports. That is why the name should change too (`14-naming.md`).

## The ten upgrades that make it a product

Each entry says what it is, why nobody else has it, what it costs, and whether it is Phase 1. The ones marked "cheap" are all cheaper than the lighting work already in the plan.

### 1. Make the notes the interface (cheap, Phase 1)

This is the only capability on the list that no competitor can copy without abandoning their architecture, because it requires the campaign to already be someone's notes.

- **Wikilinks become live navigation.** A scene's `pins:` already carry `link: "[[Secret Door]]"`. Today it is parsed and dropped. Make a pin open its note in a GM-side sidebar over the map. The GM stops alt-tabbing to Obsidian mid-description. That single change is the demo.
- **Markdown tables become rollable tables.** A note with

  ```
  | d6 | What's in the crate |
  |----|---------------------|
  | 1  | Rusted caltrops     |
  | 2  | A letter, unopened  |
  ```

  is a table you can roll, because it is a table Obsidian already renders and the GM can already edit mid-session. Foundry's roll tables live in a database and need a UI. This needs a parser you were going to write anyway.
- **Checklists become trackers.** `- [ ] Find the blacksmith` in the party note is an objective list the table can see. `- [x] Torch lit` is a state you can toggle.
- **`![[map.png]]` is scene creation.** Embed a map in a note and it is a scene. Zero configuration.

Why it matters: it makes the Markdown format load-bearing rather than a storage preference. It is also the answer to "why not just use Foundry and put my notes in a folder?"

### 2. A note is a monster (cheap, Phase 1)

Dragging a note onto the map places a token, if the note has `core.hp/ac/speed` and a `token:` image. A GM prepares an encounter by writing notes, which is what they were going to do anyway. No compendium browser, no import step, no vendor content.

Combine with an SRD import that converts public-licence statblocks into notes once, and the answer to "where are the monsters" is: in your vault, as notes, which you can edit. `14` and `11` flag the licence question; the mechanism is trivial.

### 3. Undo, and rewind the session (cheap, Phase 1)

The journal makes both nearly free, and no other VTT has either.

- **Undo** (`Ctrl+Z`) reverses the last event by appending its compensating event, never by rewriting the log.
- **Rewind** puts a scrubber on the session: drag back to seq 812 and the table is as it was then. "I revealed the whole map" stops being a session-ending embarrassment.

This is the highest ratio of "feels professional" to "effort" available anywhere on this list. It is also the feature that makes the event log *visible* to users, which is how you get people to trust it.

Design note: implement rewind as truncate-to-a-copy, not as a branch. Branches in a save file are a support burden. Keep `session.ndjson` and `session-<ts>.bak`, restore the copy on rewind, and tell the user plainly.

### 4. The session writes its own recap (moderate, Phase 1 or early 2)

At the end of a session, the journal becomes `Sessions/2026-12-08.md` in the vault: scenes opened, who moved where, what was rolled, what took damage, what died. Editable in Obsidian like everything else.

This closes a loop no competitor can close: **prep → play → recap → prep**, all in the same folder, all as text. It is the feature that makes the app feel like it belongs to the vault instead of sitting beside it. It is also the best possible answer to "what did we do last week?"

### 5. Progress determination as a genuine mechanic (moderate, Phase 2)

The deterministic core + seeded dice means a session is reproducible. Offer **share the session as a file**: a GM sends a friend the `.ndjson` and the scene, and they replay the fight move for move. This is a *verification* feature (my rule says X, prove it), a *teaching* feature (watch how a better GM runs a room), and a curiosity. Nothing else in this market can do it because everything else stores state, not history.

Cheap version first: a "replay this session" button that steps the map back through the whole log at 10× speed, for the nightly recap.

### 6. Make the reveal tools excellent (cheap, Phase 1)

The table console's whole job is what the room can see. So the GM-side controls deserve first-class design, not a debug panel:

- **Fog brush** — paint visibility by hand, for maps with no walls traced.
- **Blackout** (a single key) — the map vanishes instantly when someone walks in. Every in-person GM wants this and nobody has built it well.
- **Spotlight** — show one token or one region and nothing else.
- **Show a handout** — push an image or a note to the TV.
- **Ping and arrow** — the standard, and cheap.

These are almost all renderer-side state, not new model.

### 7. Scene switching is the moment that sells it (cheap, but demands care)

A GM prepares three scenes and swaps between them under pressure, mid-sentence. This must feel instant: preload the textures of every scene the GM has opened, keep them resident, and switch in under 300 ms. If a scene switch takes a second and a half, the app feels like software. If it is instant, it feels like a light switch.

This is polish as engineering, and it is the item most likely to be skipped because it is not a feature.

### 8. A first run that teaches by playing (cheap, but content work)

Open the app: **"Open a folder"** or **"Start a new campaign."** New campaign scaffolds the folder structure and lands in a tutorial scene: one room, one torch, one closed door, one goblin note. Five steps in an overlay — trace a wall, open the door, drag a token, roll a d20, hide a token. Each step does something visible.

Nobody reads a README to learn a VTT. This converts a curious download into a run session, and it doubles as the smoke test.

### 9. Be installable like software (moderate, Phase 1 gate)

Signed installers for Windows, macOS and Linux; auto-update; no terminal, no Rust toolchain, no `cargo run`. The current README's dev loop is a contributor path. Until a GM can install it the way they install Discord, "polished product" is not reachable, regardless of features.

This is the least interesting item and probably the most decisive one.

### 10. Campaign templates as the ecosystem (cheap, Phase 2)

A campaign template is a folder in a git repo. "New campaign from template" = copy a folder. That gives a content ecosystem with no marketplace, no review queue, no DRM and no revenue share — heist, dungeon crawl, mystery, one-shot — each with scenes, notes, tokens and rollable tables.

VTTs get their network effect from content marketplaces. This gets the same effect from the file format the project already chose, at approximately zero infrastructure cost.

## What not to build

The discipline that makes the reframe work. Each of these is a plausible request that would dilute the position:

| Do not build | Why | What to do instead |
|---|---|---|
| A character-sheet engine | This is the biggest sink in every VTT, and Obsidian is already a better sheet | Render `core` read-only on token hover; let `system:` live in the note |
| A compendium browser | A content business, not a feature | SRD → notes, once, via a tool |
| Voice or video chat | The table is in the room, and Discord exists | One link to the call in the session note |
| A mobile app | The GM is on a laptop; players are looking at a TV | Responsive player view, nothing more |
| Foundry module parity | Unbounded and backwards-looking | Import the scenes you need, once |
| A map-making tool | Different product, mature competition | Accept any PNG/WebP; integrate by file |
| Rules automation | Every ruleset is a lifetime of edge cases | Dice + HP only; humans adjudicate |
| A marketplace or accounts | Directly contradicts "no cloud, your files" | Git templates (10 above) |

The honest test for any new feature request: **does this make a Tuesday-night in-person game visibly better?** If it only makes the comparison chart better, it waits.

## What this costs and what it buys

The four cheap upgrades (1, 2, 3, 6) are all renderer and host work of the same order as the lighting wave, and two of them (wikilink sidebar, note-to-token) are smaller. Nothing here displaces the engineering plan in `05-phase-1-worksheet.md`; it reorders some of it and adds roughly one wave of work.

What it buys is that the project stops competing on a chart where it is eighth and starts being the only option for a specific, real, underserved table.

## The risk in the reframe

One failure mode, stated plainly: **calling this a table console could talk the project into a smaller market than it wants.** Online play is confirmed as a requirement, so the risk is no longer "we picked the wrong market" — it is "we let the positioning convince us not to build the thing". `15-online-play.md` is the answer: the console framing decides *sequencing*, not capability. The product is capable of all three arrangements; the room is simply where it becomes excellent first.

The survey still worth running with the first ten GMs who try it: *how many of your players are ever remote?* The answer does not change what gets built, but it decides whether remote is the headline or the second paragraph, and therefore how much of Phase 2's polishing budget goes to connection UX.

After that, a second design conversation, not a rebrand: the same product with the map on each player's own screen is a symmetric design, and the whole "hide what the TV must not see" architecture goes away. Worth one hour of thought before Phase 2, not before Phase 1.
