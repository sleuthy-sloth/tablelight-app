# 13 — Session Design and the Definition of Polish

"Polished" is not a mood. For this product it decomposes into six checkable things, and this file defines them so they can be built and reviewed rather than hoped for.

1. **Nothing is explained.** A GM who has never seen the app can run a scene without being told how.
2. **Nothing waits.** Every interaction a GM does at the table returns faster than the room notices.
3. **Nothing is lost.** No action is irreversible, and the app never asks "are you sure" about something it could simply undo.
4. **Nothing surprises.** The state is always visible: saved, connected, on which scene, showing what to whom.
5. **It fails loudly and recovers.** A missing asset, a corrupt note, a dead watcher: named, explained, and survivable.
6. **It looks deliberate.** Type, colour, spacing and motion are consistent, and the map is the brightest thing on screen.

## The arc of a session

Design the product around this sequence rather than around a feature list. Each stage has one job.

### Before: prep

The GM is in Obsidian, not in the app. The app's job here is to *not exist*, then to be ready instantly when called. Success looks like: notes and maps are written in Obsidian; a scene appears in the app because the folder changed; no import step ever.

The failure to design out: any UI in the app that duplicates something better done in Obsidian. Scene list, note editing, statblock entry — all of that belongs in the notes.

### Arrival: the first five minutes

People are arriving, talking, getting drinks. The GM is setting up. This is the highest-anxiety, highest-polish moment: if it is smooth, the night is confident; if it is fumbling, the GM apologises before the game starts.

Requirements in this window:
- The app remembers the last campaign and the last scene. Opening it is not a decision.
- The map is on the TV before anyone sits down, ideally as an attractive "waiting" frame — the title art, or the map dimmed.
- A **blackout key** is discoverable, so the GM can hide the map for one more moment of setup.
- Nothing on screen is a debug output, a URL, or a console hint. The current dev hint line ("drag tokens (writes the journal) · scroll zooms · drag pans") is exactly what must not be in the product.

### At the table: the 90% case

Ninety percent of a session is: someone moves a token, someone rolls, the GM narrates, the light changes. Optimise precisely this:

- **Token drag → drop → done.** Under 100 ms to lock, no confirmation, no dialog. If the journal rejects it, undo locally and say so in one line, without a modal.
- **Roll → result visible to the room.** One keystroke, one number, on the TV, and in the log. A fumble on this is worse than a slow map.
- **Reveal → the room gasps.** The fog brush and the door toggle are the two most theatrical controls in the app; they deserve the most attention.
- **Scene switch → under 300 ms, always.** Never a loading bar. Preload.

### Mid-fight: the stress case

Everyone is talking, initiative is written on paper, the GM is doing arithmetic. The app must not add load.

- Controls used mid-fight are on the token, not in a menu three levels deep.
- HP is visible and adjustable in one gesture.
- Every destructive action is undoable rather than confirmed.
- No network stalls, no re-render hitches, no scroll-wheel zooming while someone drags.

### When it goes wrong: the recovery case

The moments that decide whether a GM trusts the app:

- A token dropped off the map: snapped back, explained in one line.
- A note broken by a half-typed YAML block in Obsidian: the scene *stays as it was*, and the toolbar shows "1 file needs attention" with the file name and the fault. It never blanks the map.
- A missing map image: a labelled placeholder, not a black screen.
- A power cut: reopen, everything returns, and if the tail was torn the app says so once, plainly, and keeps a backup.
- A wrong reveal: undo.

The current code fails this case in one place worth naming: parse errors are discarded silently (`watcher.rs`), so a broken note produces no signal at all. `03-defects.md` D6.

### After: the close

The session ends. The GM wants to remember what happened and to prep the next one. The recap note (upgrade 4 in `12-product-elevation.md`) is the payoff, and it is the only reason a GM opens the app *between* sessions. That matters: it turns a per-session tool into a per-campaign one.

## Latency budgets, as user experience

Every one of these is a feeling, not a benchmark. They come from `09-performance.md`, restated as the sensation they create.

| Interaction | Budget | Feels like |
|---|---|---|
| Token drag follows the pointer | 1 frame | Direct |
| Drop to committed state | 100 ms | Instant |
| Roll to visible result | 150 ms | Immediate |
| Scene switch | 300 ms | A light switch |
| Fog brush stroke to visible | 50 ms | Drawing |
| App open to last scene | 1 s | Remembering |
| Opening a campaign from cold | 2 s | Fine |
| Anything over 1 s for the above | — | Broken |

The rule that follows: **anything that can be over 300 ms gets a skeleton or an animation, never a spinner.** A spinner is an admission.

## The first-run specification

Five screens, no more.

1. **What this is** — one sentence and one picture of a table with a screen. Two buttons: *Open a folder*, *Start a new campaign*.
2. **Open or scaffold** — pick a folder (shows what was detected: 3 scenes, 12 actors, 1 problem) or pick a template. Never an empty state without an action.
3. **The tutorial scene** — opens straight into a small room with one torch, one door, one goblin note, and one overlay of five steps. Each step is completed by doing it, and ticks off.
4. **Put it on the screen** — a display picker with the TV highlighted. One button.
5. **Close the overlay forever.** Never show it again unless asked.

Steps 3 and 4 are the product demo, the onboarding, and the smoke test in one artefact. Ship the tutorial scene as a vault in the repo alongside `yarrow-hollow`.

## The polish checklist

Concrete, checkable, and mostly cheap. This is the list that separates a beta from a product.

**Visual**
- Consistent type scale and spacing; no default browser or OS controls anywhere.
- The map is the brightest element; chrome is dark and recedes.
- Hidden tokens are *visibly* different for the GM without shouting (35% is already right).
- Token images are never stretched: preserve aspect, crop to circle or square consistently.
- Loading states exist for every async surface, including the first one.

**Interaction**
- Every control has a keyboard path, and the five most-used ones are single keys.
- Hover states, focus rings, and a visible focus order (this is also accessibility).
- No action requires a modal confirmation if it can be undone.
- The cursor communicates mode: pan, drag, trace, fog.

**State and honesty**
- A persistent, quiet "saved" indicator with a timestamp, not a toast.
- The current scene, the display target, and the player/table role are always visible.
- Errors name the file and the fault, and never say "something went wrong".
- The app never shows a number it has not verified: if the AC came from a file that failed to parse, say so.

**Accessibility, because the screen is projected**
- Minimum 16 px body text; the TV view scales, it does not shrink.
- A high-contrast theme, and token outlines that survive colour-blindness.
- Nothing communicates state by colour alone.
- Reduced-motion respected for flicker, fog transitions and camera moves.

**The room**
- No sound by default. Any sound is opt-in and has a mute on the first screen it appears on.
- The TV view never shows GM-only chrome, URLs, or errors — a failure on the TV should be a quiet card, not a stack trace in front of six people.

## What polish is not

- **Not a feature.** Adding a tool to a rough experience makes it rougher.
- **Not animation everywhere.** Motion that does not explain a state change is noise; a scene switch should feel instant, not choreographed.
- **Not a theme.** A dark palette does not make software finished; the type scale and spacing do.
- **Not infinite scope.** The checklist above is finite, and finishing it is worth more than any three features it would displace.

## The measure

One number, and it is not a benchmark: **how many times during a session does the GM apologise to the room?**

A GM says "sorry, one second", "sorry, it's loading", "sorry, that's the wrong map", "sorry, I can't remember how to…" when software intrudes. The polish target for Phase 1 is zero apologies in a three-hour session, minus the ones caused by the story.
