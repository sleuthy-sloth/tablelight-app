# 10 — Community and Launch

Gridloom has 0 stars, 0 forks and 0 watchers. That is the starting point for every decision here. The audience described below is a reasoned guess from the project's own positioning, not a market study. No external data was gathered for this file.

## The position that is actually unoccupied

Owlbear Rodeo, Foundry, Roll20 and Tabletop Simulator all exist, are well known, and are not going to be displaced by a pre-alpha. The gap Gridloom can occupy is narrower and sharper:

> A campaign is a folder of Markdown you already keep in Obsidian, and the table can see it change while you play, with no server to run.

The three phrases doing the work are "a folder you already keep", "in Obsidian" and "no server". Each excludes a large competitor. Foundry needs a server. Owlbear and Roll20 keep your content on their systems. None of them edits the campaign in the tool a GM already uses for notes.

Every piece of launch material should lead with that sentence, or with the demo that shows it. Lead with the feature list and the project reads as one more VTT.

## Audience

Three groups, in the order they are likely to matter. These are hypotheses to test, not established segments.

1. **Obsidian TTRPG users**, who already keep campaign notes in Markdown and already feel the friction of running a game from notes plus a separate map tool. Strongest fit, smallest group to reach directly.
2. **Self-hosters and homelab users**, who will value the no-cloud and no-subscription stance and will run the signalling relay. Smaller, very vocal, and useful as early testers.
3. **GMs leaving Roll20 or Foundry** over cost, hosting or content lock-in. Largest group, hardest to win, and the messaging must not attack the incumbents. The README's comparison table is the right tone: factual, with the cost and lock-in rows.

Where they gather (to check, not assume): Obsidian community forums and its Discord, the r/ObsidianMD and r/rpg communities, TTRPG tool discussion threads, and the self-hosted subreddits. Confirm each channel's rules on self-promotion before posting, and post where a maintainer is present to answer questions.

## The launch asset

The launch asset is a 40-second video, not a feature list. The shot that sells it:

1. A top-down map of Yarrow Hollow on a screen, a torch casting soft light, fog over unexplored rooms.
2. A cut to Obsidian, the GM edits the goblin's AC in the note.
3. A cut back to the map. The AC has changed, and the hidden sentry is still hidden.
4. A closing frame: the vault folder, and the words "no server".

Until dynamic lighting exists (wave 4), do not record this video. A video that shows flat fog and no light gets judged as a prototype, which is accurate and sinks the launch. The live-edit shot depends on wave 1 and on the watcher being wired (D7), so it is also the test of whether the headline promise works.

Keep a second, shorter asset: a 10-second loop of a wall being traced and a door opening, for the README and social posts.

## Documentation to write before any launch

The repository has an architecture document and a README. A contributor or a curious GM needs more than that.

| Document | Purpose | Owner's cost |
|---|---|---|
| `CONTRIBUTING.md` | How to build, test, and submit a change; the "small and scoped" rule from the project's own style | Half a day |
| `SECURITY.md` | How to report a vulnerability; scope (local app, signalling relay) | One hour |
| `CODE_OF_CONDUCT.md` | Standard contributor covenant, unmodified | Ten minutes |
| `docs/TESTING.md` | The manual session script from `07-testing.md` | Two hours |
| `docs/adr/` | Short decision records for the items in `11-risks-decisions.md` | One hour each, written as decisions are made |
| `docs/VAULT.md` | The file format as a user-facing reference, separate from the architecture's design rationale | Half a day; this is the document Obsidian users will read |
| `CHANGELOG.md` | Keep-a-changelog format, from the first tag | Ongoing |

`docs/VAULT.md` matters more than it looks. The architecture document explains why the format is the way it is. A user wants to know what to write in a scene file. Those are different readers, and the current repository serves only the first.

Do not write a documentation site yet. A `docs/` folder rendered by GitHub is enough until there is a release.

## Contribution rails

An open-source project with a sharp design and no contributor path loses people who want to help. The defect list in `03-defects.md` is already a list of well-specified tasks. Use it.

- Label issues from `03-defects.md`, one per defect, with the severity in the title. P0 items are `good first issue` only where the fix is contained; D1 and D2 need an experienced contributor.
- Mark the worksheet tasks in `05-phase-1-worksheet.md` as `help wanted` where they are self-contained: the golden corpus fixtures, the dice expression parser, the fuzz target for `replay`.
- Keep a `ROADMAP` issue pinned that links to the phase document, so a contributor can see what is out of scope before writing code for it.
- Say no to Phase 3 and Phase 4 items in issues, with the cut-list reference, rather than leaving them open-ended. A closed "not in Phase 1" is kinder than an unanswered feature request.

## Release cadence

Pre-alpha releases should be frequent enough to show progress and rare enough to avoid support load.

- Tag an alpha at the end of each wave that changes the file format, and at each phase exit. Waves 0 and 1 change identity and journal behaviour, so they warrant one tag between them.
- Each alpha ships the example vault, the changelog section and a release note that states any format change in plain words.
- Do not promise dates. Promise the exit criterion and the next tag.

## What to avoid

- **Announcing before the demo works.** The first post sets the reputation. A post that says "pre-alpha, here is the plan" will be read as vapourware by everyone who has seen the pattern before. Post when the Obsidian-edit shot works.
- **Attacking incumbents.** The comparison table in the README is factual and sufficient. A post that calls Foundry bloated will attract the wrong argument and lose the people who use Foundry and would otherwise try a second tool.
- **Promising Phase 2 in public.** P2P is the feature most people will ask about first. Say it is planned, with the exit criterion, and do not give a date.
- **Asking for stars as the goal.** The useful signal is the first ten GMs who run a real session and report what broke.

## First external milestone

Five people who are not the author run the end-to-end check in `05-phase-1-worksheet.md` from a clean clone, and report which step failed. That is a better launch gate than any public metric, and it is cheap.

## Open questions for the maintainer

These cannot be answered from the repository. They are listed in `11-risks-decisions.md` as well, where they belong with the rest of the decisions:

- Is the audience Obsidian-first or GM-first? The answer changes the launch copy and the first demo.
- Will the project accept outside contributions to `vtt-core` before a second maintainer exists? The purity rules are easy to break by accident, and review capacity is the constraint.
- Is a public signalling instance offered, or is self-hosting the only supported path? See R-6.
