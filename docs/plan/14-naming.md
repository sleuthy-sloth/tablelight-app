# 14 — Naming

## Verdict up front

**Rename, but understand that the name is worth about a tenth of what the tagline is worth.** "Local-first virtual tabletop" — the current first line — is a category label that describes the technology. It is the single weakest sentence in the project, and fixing it matters more than the rename.

On the name: `Gridloom` is a 6/10. It is not embarrassing and it is not taken by a game, which already puts it ahead of most candidates I tested. But it points at the wrong thing, and there is never a cheaper moment to change it than now — four commits, no users, no released installer, and crate names (`vtt-core`, `vtt-host`) that are already neutral and would not have to change.

## Why "Gridloom" is weaker than it looks

**1. "Grid" names the least differentiated part.** A grid is a shared feature of every VTT ever made. Worse, the whole product decision in the current plan is that Phase 1 is *grid-snap only*, with hex deferred and gridless never promised. So the name leads with the one thing the project is explicitly not investing in yet.

**2. "Gridloom" reads like a library.** Grid layout, grid engine, grid system. That is a plausible npm package and not a plausible thing a GM says out loud on a Tuesday: *"I'll get Gridloom up."* It is awkward in a sentence, mostly because of the double hard consonant.

**3. "Loom" carries a strong, unrelated association.** Loom is a widely known async-video tool. The audiences barely overlap, so this is not a trademark problem in practice — but it is a *recall* problem: "loom" means screen recording to a large number of people, and any "-loom" name fights that association. The project's topic tags and README already have to do the work of explaining that it is not about video.

Against that: it is distinctive, spellable, unoccupied by any VTT or game, and already written into 18.7 KB of design documentation. If the maintainer would rather spend the next month on the product than on a rename, keeping it is a defensible choice and this file should not be read as insisting.

## The finding that changes the shortlist

I checked candidate names against the GitHub repository and account namespace (users and organisations share it, so a name that resolves is taken for both). The result was consistent enough to be a finding in its own right.

**Every warm-fantasy compound is already an indie game:**

| Candidate | What already holds it |
|---|---|
| Hearthwick | A cozy fantasy life sim; "Hearthwick Inn", a game with its own engine; a releases repo; plus the account `hearthwick` |
| Emberwell | Six repos, all games — an idle creature collector, an arcade game, a metroidvania demo |
| Mothlight | 106 repos including a metroidvania, a threat-intel SIEM and a runner; the account `mothlight` since 2017 |
| Wicklight | A lighthouse-defence game, an agent harness, an HTTP proxy |
| Tallow | A Tor front-end (561 stars), a Rust dark-fantasy roguelike, a coding-agent CLI with its own site, `clearlinux/tallow`, and Tallowmere |
| Weft | 1,144 repos: a 2,000-star AI-orchestration language, a 524-star task manager, a 410-star Rust project, and a 624-star MIT video editor with a `.com` |

That is not bad luck. It is the natural result of the "two warm English nouns" register being exactly the register indie games mine for titles. Picking from it means competing for search results with shipped games.

**Every plain English word is already claimed as an account.** `commonroom`, `chalkline`, `unfurl`, `lampwick`, `vellum`, `marginalia`, `tablelight`, `tableloom` — all resolve to existing users or organisations. Even `gridloom` is taken (a dormant account from December 2024 with no repositories).

Two conclusions worth acting on:

- **Handle ≠ name.** Do not choose a product name by account availability. Product names live at `get<name>`, `<name>hq` or `<name>-app` on GitHub, and this is normal. The real constraints are trademark and domain, which I could not check from here.
- **The mood register is a trap.** Names that sound like a fantasy novel sound like a fantasy *game*, and the market for fantasy-game-sounding tools is already crowded. The names that worked for tools in this space are flat and material: *Foundry*, *Obsidian*, *Owlbear*.

## The naming tests

Three tests, in order of how much they predict success:

1. **The room test.** Say it out loud in a sentence: *"I'll put it up on [name]."* If it needs repeating, or the sentence sounds silly, it fails. This is the test that kills most fantasy names and it is the one that matters.
2. **The category test.** Does the name fight the category label? A name that sounds like a game will be assumed to be a game. A name that sounds like a tool gets tried by a GM.
3. **The search test.** Does page one belong to you within a year? Coined words win automatically; common words never do.

A fourth test that only matters later: does it survive being said by someone who has never seen it written? If a listener cannot spell it, it will not be found.

## Shortlist

Ranked, with the risk stated honestly. None of these has been trademark or domain checked.

### 1. Tablelight — recommended

The light on the table. Names both halves of the reframe in two ordinary words: *table* (in person, the console) and *light* (the fog, the vision, the thing the product does that others charge for).

- **Strengths**: instantly understood; no fantasy baggage; works in the room test (*"put it up on Tablelight"*); a plausible tool, not a toy; ages well if the grid ever disappears.
- **Risks**: reads faintly like a lamp or a light fixture. The account is taken, so the org would be `tablelight-app` or similar. The .com is likely gone or expensive; a `.app` or `.dev` is a fine substitute for a desktop tool.
- **Why it beats Gridloom**: it names the *table* and the *light* rather than the grid, and it does not collide with "loom".

### 2. Tomelight — runner-up

*Tome* (the campaign, the notes) + *light*. Encodes the notes-as-campaign idea more precisely than Tablelight does, which matters because the notes are the actual moat.

- **Strengths**: distinctive, two real words, immediately parseable; the strongest fit if the notes-first angle (upgrade 1 in `12-product-elevation.md`) becomes the headline.
- **Risks**: "tome" is a slightly literary, slightly fantasy word, so it sits closer to the register this file warns about. The room test is a little weaker than Tablelight's.
- **Pick this over Tablelight if** the pitch leads with "your campaign is your notes" rather than "the table".

### 3. Longtable — alternative

The long table everyone sits at. Pure in-person signal, no light metaphor, no fantasy.

- **Strengths**: warm without being whimsical; strongly evokes the thing it is for; easy in a sentence.
- **Risks**: no mention of the map or the screen, so it under-sells the product's actual work; may already be used by a furniture or events business.

### 4. A coined word — the safe option

If the goal is "never fight anyone for search results", invent one. The constraint is that it must be sayable and spellable on first hearing, which rules out most coinages. I do not have a candidate I would recommend over the two above, and I would rather say so than pad this list: coining well is a task for someone who can sit with a word for a week, not a table generated in an afternoon.

### 5. Keep Gridloom

Legitimate. Fix the tagline, keep the name, spend the saved effort on wave 0 and the lighting. If the choice is between a rename and the data-safety work in `03-defects.md`, do the data safety. The name has never lost anyone a session.

If keeping it, one change: stop leading with "Grid".

## The tagline, which matters more

The README currently opens with a category label. Replace it with three lines in this order — benefit, then proof, then comparison.

| Slot | Now | Should be |
|---|---|---|
| One-liner | "A local-first virtual tabletop." | "Your campaign is a folder of notes. Your table is a screen." |
| Proof | "No cloud service, no subscription, no Docker container, no port forwarding." | Keep — this is the strongest sentence in the README already |
| Category | (absent) | "A table console for in-person RPGs." — one line, for people who need the word |

The benefit line does the work the name cannot: it tells a GM what changes about their Tuesday. It also pre-qualifies the audience, which is what a good tagline is for.

## How to verify a name before committing

Do these in order, and stop at the first hard block. None of it can be done from here.

1. **Shout it.** Say *"I'll get [name] up"* to someone who is not in the conversation, and ask them to spell it. Two failures and it is out.
2. **Trademark.** Search USPTO (TESS), EUIPO and UKIPO for the exact word and close variants in classes 9 (software) and 41 (games, entertainment). A live mark in class 9 for software is a stop sign, not a negotiation.
3. **Domain.** Check `.com` first; if it is parked at a silly price, check `.app`, `.dev` and `.io`. For a desktop app, `.app` is genuinely fine — the domain is for the site, not the product.
4. **Stores and packages.** App Store, Microsoft Store, Steam (in case of a future listing), npm, crates.io, PyPI. A collision on any of these is a rename of that artefact, not of the product, so it is usually navigable.
5. **Account.** Pick the suffix you will live with: `get[name]`, `[name]hq`, `[name]-app`. Check it is free. Then stop caring about the bare handle.
6. **Search the phrase.** Search the exact name plus "rpg", "vtt", "tabletop" and "obsidian". If page one is a shipped game, walk away regardless of trademark status, because you will lose the search forever.

## One recommendation, plainly

If the maintainer wants one instruction rather than a menu: **rename to Tablelight, put "Your campaign is a folder of notes. Your table is a screen." under it, and spend the effort saved by not agonising over the name on wave 0 of `05-phase-1-worksheet.md`.** If the trademark search blocks it, fall back to Tomelight. If both are blocked, keep Gridloom and fix the tagline — a good tagline under a mediocre name outperforms a good name with a category label underneath it.
