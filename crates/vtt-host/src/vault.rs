//! Frontmatter splitting + definition parsing.
//!
//! Splitting is deliberately naive — the document must START with `---`
//! and the first subsequent line that is exactly `---` closes the block.
//! That matches Obsidian's behaviour, including its quirks, which is the
//! compatibility contract that matters more than YAML 1.2 pedantry here.

use crate::{classify, HostError, PathClass, Result};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use vtt_core::defs::{Actor, Definition, Scene};
use vtt_core::{Event, State};

/// Split a Markdown document into (frontmatter YAML, body).
/// Returns `None` when the document has no frontmatter block.
pub fn split_frontmatter(md: &str) -> Option<(&str, &str)> {
    let md = md.strip_prefix('\u{feff}').unwrap_or(md); // BOM
    let after_open = md.strip_prefix("---\n").or_else(|| md.strip_prefix("---\r\n"))?;

    let mut offset = 0usize;
    for line in after_open.split_inclusive('\n') {
        let line_trim = line.strip_suffix('\n').unwrap_or(line);
        let line_trim = line_trim.strip_suffix('\r').unwrap_or(line_trim);
        if line_trim == "---" {
            let yaml = &after_open[..offset];
            let body = &after_open[offset + line.len()..];
            return Some((yaml, body));
        }
        offset += line.len();
    }
    None
}

/// Parse a definition by sniffing its `type:` key, then validating.
/// Unknown extra frontmatter keys are ignored — the human owns the file.
pub fn parse_definition(md: &str, path: &str) -> Result<Definition> {
    let probe: serde_json::Value = yaml_value_of(md, path)?;
    match probe.get("type").and_then(|v| v.as_str()) {
        Some("scene") => Ok(Definition::Scene(parse_scene(md, path)?)),
        Some("actor") => Ok(Definition::Actor(parse_actor(md, path)?)),
        other => Err(HostError::Invalid {
            path: path.into(),
            why: format!(
                "missing or unknown `type:` (expected scene | actor, got {:?})",
                other
            ),
        }),
    }
}

pub fn parse_scene(md: &str, path: &str) -> Result<Scene> {
    let (yaml, _) = frontmatter(md, path)?;
    let scene: Scene = serde_yaml::from_str(yaml)
        .map_err(|e| HostError::Invalid { path: path.into(), why: e.to_string() })?;
    scene
        .validate()
        .map_err(|why| HostError::Invalid { path: path.into(), why })?;
    Ok(scene)
}

pub fn parse_actor(md: &str, path: &str) -> Result<Actor> {
    let (yaml, _) = frontmatter(md, path)?;
    let actor: Actor = serde_yaml::from_str(yaml)
        .map_err(|e| HostError::Invalid { path: path.into(), why: e.to_string() })?;
    actor
        .validate()
        .map_err(|why| HostError::Invalid { path: path.into(), why })?;
    Ok(actor)
}

fn frontmatter<'a>(md: &'a str, path: &str) -> Result<(&'a str, &'a str)> {
    split_frontmatter(md).ok_or_else(|| HostError::Invalid {
        path: path.into(),
        why: "no frontmatter block (file must start with ---)".into(),
    })
}

fn yaml_value_of(md: &str, path: &str) -> Result<serde_json::Value> {
    let (yaml, _) = frontmatter(md, path)?;
    serde_yaml::from_str(yaml)
        .map_err(|e| HostError::Invalid { path: path.into(), why: e.to_string() })
}

// ---------------------------------------------------------------------------
// The vault scan (H2): vtt-host can open a campaign folder and return an
// index of every definition by stable id, keeping per-file problems.
// ---------------------------------------------------------------------------

/// A definition in the vault, indexed by its stable `id:`.
#[derive(Debug, Clone)]
pub struct IndexedDefinition {
    pub id: String,
    /// Vault-relative path.
    pub path: PathBuf,
    pub definition: Definition,
}

/// A file the scan could not index. Kept, never dropped (D6): a broken
/// note is visible in the UI, and a broken scene never blanks the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultProblem {
    pub path: PathBuf,
    pub why: String,
}

/// A scanned campaign vault.
#[derive(Debug)]
pub struct Vault {
    pub root: PathBuf,
    /// Definitions by id, in id order — two scans always agree.
    pub definitions: BTreeMap<String, IndexedDefinition>,
    pub problems: Vec<VaultProblem>,
}

impl Vault {
    pub fn open(root: &Path) -> Result<Vault> {
        let root = root.canonicalize()?;
        let mut vault = Vault {
            root,
            definitions: BTreeMap::new(),
            problems: Vec::new(),
        };
        vault.scan();
        Ok(vault)
    }

    /// Rebuild the index and the problem list. Deterministic: files are
    /// visited in sorted path order, so the same folder scans the same way.
    pub fn scan(&mut self) {
        self.definitions.clear();
        self.problems.clear();
        let mut files = Vec::new();
        collect_definition_files(&self.root, &self.root, &mut files);
        files.sort();
        for file in files {
            let Ok(rel) = file.strip_prefix(&self.root) else {
                continue;
            };
            // Campaign.md names the default scene (D5); it is vault
            // metadata, not a definition, and never a problem.
            if rel == Path::new("Campaign.md") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue; // deleted mid-scan
            };
            let rel_string = rel.to_string_lossy().into_owned();
            match parse_definition(&text, &rel_string) {
                Ok(definition) => {
                    let id = match &definition {
                        Definition::Scene(s) => s.id.clone(),
                        Definition::Actor(a) => a.id.clone(),
                    };
                    if let Some(existing) = self.definitions.get(&id) {
                        self.problems.push(VaultProblem {
                            path: rel.to_path_buf(),
                            why: format!(
                                "duplicate id `{id}` — also claimed by {}; give one a distinct `id:`",
                                existing.path.display()
                            ),
                        });
                    } else {
                        self.definitions.insert(
                            id.clone(),
                            IndexedDefinition {
                                id,
                                path: rel.to_path_buf(),
                                definition,
                            },
                        );
                    }
                }
                Err(e) => self.problems.push(VaultProblem {
                    path: rel.to_path_buf(),
                    why: e.to_string(),
                }),
            }
        }
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.definitions.get(id).and_then(|d| match &d.definition {
            Definition::Scene(s) => Some(s),
            _ => None,
        })
    }

    pub fn actor(&self, id: &str) -> Option<&Actor> {
        self.definitions.get(id).and_then(|d| match &d.definition {
            Definition::Actor(a) => Some(a),
            _ => None,
        })
    }

    /// The scene a fresh session opens: `Campaign.md`'s `default_scene:`
    /// if it names a known scene, else the first scene by id (D5).
    pub fn default_scene(&self) -> Option<&Scene> {
        if let Some(id) = campaign_default_scene(&self.root) {
            if let Some(scene) = self.scene(&id) {
                return Some(scene);
            }
        }
        self.definitions
            .values()
            .find_map(|d| match &d.definition {
                Definition::Scene(s) => Some(s),
                _ => None,
            })
    }

    /// D-3's one rule: a campaign has one live journal, at a fixed place.
    /// Rotation, if ever added, must keep sequence numbers campaign-global
    /// (D20) — which is why this is a rule, not a discovery.
    pub fn journal_path(root: &Path) -> PathBuf {
        root.join(".vtt").join("session.ndjson")
    }
}

fn campaign_default_scene(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("Campaign.md")).ok()?;
    let (yaml, _) = split_frontmatter(&text)?;
    let value: serde_yaml::Value = serde_yaml::from_str(yaml).ok()?;
    value.get("default_scene")?.as_str().map(Into::into)
}

/// Every `*.md` the scanner treats as a definition, recursively. Uses
/// `classify` so `.vtt/`, `.obsidian/`, `assets/derived/` and dot paths are
/// excluded exactly the way the watcher excludes them.
fn collect_definition_files(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_definition_files(&path, root, out);
        } else {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            if classify(rel) == PathClass::Definition {
                out.push(path);
            }
        }
    }
}

/// The path guard, moved from vtt-dev (H2). Static — the guard needs no
/// scan. `None` means "refuse": any escape attempt, any directory, any
/// missing file.
pub fn resolve(root: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() {
        return None;
    }
    let rel_path = Path::new(rel);
    for component in rel_path.components() {
        match component {
            Component::Normal(_) => {}
            _ => return None, // RootDir, Prefix, CurDir, ParentDir — reject
        }
    }
    let full = root.join(rel_path);
    if !full.is_file() {
        return None;
    }
    Some(full)
}

// ---------------------------------------------------------------------------
// Host-boundary validation (D14). `apply` stays vault-blind; the host
// checks what the vault knows before an event reaches the journal.
// ---------------------------------------------------------------------------

/// Validate an event against the scanned vault and the current state.
/// Returns a human sentence naming what is wrong — shown to the GM, never
/// a stack trace.
pub fn validate_event(
    vault: &Vault,
    state: &State,
    event: &Event,
) -> std::result::Result<(), String> {
    match event {
        Event::TokenPlaced { actor, cell, .. } => {
            if vault.actor(actor).is_none() {
                return Err(format!(
                    "actor `{actor}` is not in the vault — tokens can only be placed for \
                     actors that exist (check the `id:` in the actor's frontmatter)"
                ));
            }
            check_cell(vault, state, *cell)?;
        }
        Event::TokenMoved { to, .. } => check_cell(vault, state, *to)?,
        _ => {}
    }
    Ok(())
}

fn check_cell(
    vault: &Vault,
    state: &State,
    (col, row): (i32, i32),
) -> std::result::Result<(), String> {
    if col < 0 || row < 0 {
        return Err(format!(
            "cell ({col},{row}) is outside the map — cells start at 0"
        ));
    }
    // Against the map's recorded size, when the scene records one. Without
    // `map_size:` the host cannot know the bounds and accepts the cell —
    // the renderer clips visually instead.
    let Some(scene) = state.scene.as_ref().and_then(|id| vault.scene(id)) else {
        return Ok(());
    };
    let Some((width, height)) = scene.map_size else {
        return Ok(());
    };
    if scene.grid.cell == 0 {
        return Ok(());
    }
    let cols = (width / scene.grid.cell) as i32;
    let rows = (height / scene.grid.cell) as i32;
    if col >= cols || row >= rows {
        return Err(format!(
            "cell ({col},{row}) is outside the map — {cols}×{rows} cells at {}px",
            scene.grid.cell
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtt_core::defs::{FogMode, GridType, VisionMode};

    const SCENE: &str = "---\ntype: scene\nid: yarrow-hollow\nschema: 1\nname: Yarrow Hollow\nmap: assets/maps/yarrow-hollow.webp\ngrid:\n  type: square\n  cell: 70\n  origin: [140, 70]\nwalls:\n  - { a: [140, 70], b: [210, 70], kind: wall }\n  - { a: [210, 70], b: [210, 210], kind: door, closed: true }\nlights:\n  - id: torch-bar\n    pos: [245, 105]\n    cell_radius: 12\n    color: \"#ff9a3c\"\n    intensity: 0.85\n    flicker: true\nfog:\n  mode: explored\n  mask: assets/derived/yarrow-hollow.fog.png\npins:\n  - { id: crack, pos: [525, 175], label: \"Loose masonry\", link: \"[[Secret Door]]\" }\n---\nThe goblin sentries rotate every two hours.\n";

    const ACTOR: &str = "---\ntype: actor\nid: grimm-wedge\nschema: 1\nname: Grimm Wedge\nkind: pc\ntoken: assets/tokens/grimm.png\ntoken_size: medium\ncore:\n  hp: 34\n  max_hp: 40\n  ac: 16\n  speed: 30\n  vision:\n    range: 6\n    mode: darkvision\n    tint: \"#7ab8ff\"\nsystem:\n  ruleset: dnd5e-2024\n  level: 5\n  abilities: { STR: 16, DEX: 14, CON: 14, INT: 10, WIS: 12, CHA: 10 }\nconditions: []\n---\n## Background\n";

    #[test]
    fn splits_frontmatter_and_body() {
        let (yaml, body) = split_frontmatter(SCENE).unwrap();
        assert!(yaml.contains("name: Yarrow Hollow"));
        assert!(body.starts_with("The goblin sentries"));
        assert!(split_frontmatter("just prose, no yaml").is_none());
        // CRLF documents split the same
        let crlf = "---\r\ntype: scene\r\nname: X\r\n---\r\nbody\r\n";
        let (yaml, body) = split_frontmatter(crlf).unwrap();
        assert!(yaml.contains("name: X"));
        assert!(body.starts_with("body"));
    }

    #[test]
    fn parses_the_documented_scene() {
        let Definition::Scene(scene) = parse_definition(SCENE, "Scenes/Yarrow Hollow.md").unwrap()
        else {
            panic!("expected a scene");
        };
        assert_eq!(scene.id, "yarrow-hollow");
        assert_eq!(scene.schema, 1);
        assert_eq!(scene.name, "Yarrow Hollow");
        assert_eq!(scene.grid.kind, GridType::Square);
        assert_eq!(scene.grid.cell, 70);
        assert_eq!(scene.walls.len(), 2);
        assert_eq!(scene.walls[1].kind, vtt_core::defs::WallKind::Door);
        assert!(scene.walls[1].closed);
        assert_eq!(scene.lights[0].id, "torch-bar");
        assert_eq!(scene.lights[0].intensity, 0.85);
        assert!(scene.lights[0].flicker);
        assert_eq!(scene.fog.mode, FogMode::Explored);
        assert_eq!(scene.pins[0].label, "Loose masonry");
    }

    #[test]
    fn parses_the_documented_actor() {
        let Definition::Actor(actor) = parse_definition(ACTOR, "Actors/PCs/Grimm Wedge.md")
            .unwrap()
        else {
            panic!("expected an actor");
        };
        assert_eq!(actor.name, "Grimm Wedge");
        assert_eq!(actor.core.hp, 34);
        assert_eq!(actor.core.vision.mode, VisionMode::Darkvision);
        // the system block stays opaque but survives intact
        let system = actor.system.as_ref().unwrap();
        assert_eq!(system["ruleset"], "dnd5e-2024");
        assert_eq!(system["abilities"]["STR"], 16);
    }

    #[test]
    fn invalid_definitions_report_like_a_compiler() {
        // actor requires `core` — a scalar where the map belongs must fail
        let bad_actor = "---\ntype: actor\nname: X\ntoken: t.png\ncore: nope\n---\n";
        let err = parse_definition(bad_actor, "Actors/X.md").unwrap_err().to_string();
        assert!(err.contains("Actors/X.md"), "error names the file: {err}");

        // a scene with a non-numeric grid cell is a type error
        let bad_cell =
            "---\ntype: scene\nname: X\nmap: m.png\ngrid:\n  type: square\n  cell: not_a_number\n---\n";
        let err = parse_definition(bad_cell, "Scenes/X.md").unwrap_err().to_string();
        assert!(err.contains("Scenes/X.md"), "error names the file: {err}");

        let no_type = "---\nname: X\n---\n";
        let err = parse_definition(no_type, "Scenes/X.md").unwrap_err().to_string();
        assert!(err.contains("type"), "error explains the problem: {err}");

        let broken_yaml = "---\ntype: scene\nname: [unclosed\n---\n";
        assert!(parse_definition(broken_yaml, "Scenes/X.md").is_err());
    }

    #[test]
    fn identity_is_required_and_stable() {
        // H1: `id:` is the stable identity the journal stores. A file
        // without it is rejected with an explanation, not silently keyed
        // on something derived.
        let no_id = "---\ntype: actor\nname: Grimm Wedge\nkind: pc\ntoken: t.png\ncore:\n  hp: 1\n  max_hp: 1\n  ac: 10\n  speed: 30\n  vision:\n    range: 6\n    mode: normal\n---\n";
        let err = parse_definition(no_id, "Actors/PCs/Grimm Wedge.md")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("Actors/PCs/Grimm Wedge.md") && err.contains("id:"),
            "error names the file and the missing identity: {err}"
        );

        // renaming the DISPLAY name does not touch the identity
        let renamed = ACTOR.replace("name: Grimm Wedge", "name: G. Wedge-Ashenfallow");
        let Definition::Actor(actor) = parse_definition(&renamed, "Actors/PCs/Grimm Wedge.md")
            .unwrap()
        else {
            panic!("expected an actor");
        };
        assert_eq!(
            actor.id, "grimm-wedge",
            "the id survives a display-name edit"
        );
        assert_eq!(actor.name, "G. Wedge-Ashenfallow");
    }

    #[test]
    fn a_newer_schema_is_rejected_naming_the_file() {
        let future = "---\ntype: scene\nid: x\nschema: 2\nname: X\nmap: m.png\n---\n";
        let err = parse_definition(future, "Scenes/X.md").unwrap_err().to_string();
        assert!(
            err.contains("Scenes/X.md") && err.contains("schema: 2"),
            "the error names the file and the offending version: {err}"
        );

        // a missing schema defaults to the current version
        let no_schema = "---\ntype: scene\nid: x\nname: X\nmap: m.png\n---\n";
        let Definition::Scene(scene) = parse_definition(no_schema, "Scenes/X.md").unwrap() else {
            panic!("expected a scene");
        };
        assert_eq!(scene.schema, 1, "missing schema defaults to 1");
    }

    // -- the vault scan (H2) ------------------------------------------------

    fn write_actor(path: &std::path::Path, id: &str, name: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(
                "---\ntype: actor\nid: {id}\nschema: 1\nname: {name}\nkind: pc\ntoken: t.png\n\
                 core:\n  hp: 1\n  max_hp: 1\n  ac: 10\n  speed: 30\n  vision:\n    range: 6\n    mode: normal\n---\n"
            ),
        )
        .unwrap();
    }

    fn write_scene(path: &std::path::Path, id: &str, name: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(
                "---\ntype: scene\nid: {id}\nschema: 1\nname: {name}\nmap: m.webp\n\
                 map_size: [1120, 840]\ngrid:\n  type: square\n  cell: 70\n  origin: [0, 0]\n---\n"
            ),
        )
        .unwrap();
    }

    fn fixture_vault() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write_scene(&dir.path().join("Scenes/B.md"), "b-shadowfen", "Shadowfen");
        write_scene(&dir.path().join("Scenes/A.md"), "a-yarrow", "Yarrow Hollow");
        write_actor(&dir.path().join("Actors/Grimm.md"), "grimm-wedge", "Grimm Wedge");
        // one broken file: half-typed YAML in Obsidian
        std::fs::create_dir_all(dir.path().join("Journals")).unwrap();
        std::fs::write(dir.path().join("Journals/Broken.md"), "---\ntype: actor\nname: [unclosed\n---\n")
            .unwrap();
        dir
    }

    #[test]
    fn scan_indexes_deterministically_and_keeps_problems() {
        let dir = fixture_vault();

        let first = Vault::open(dir.path()).unwrap();
        let second = Vault::open(dir.path()).unwrap();
        let keys: Vec<&str> = first.definitions.keys().map(String::as_str).collect();
        let keys2: Vec<&str> = second.definitions.keys().map(String::as_str).collect();
        assert_eq!(keys, keys2, "two scans of the same folder agree");
        assert_eq!(keys, vec!["a-yarrow", "b-shadowfen", "grimm-wedge"]);

        // the broken file is kept, named, and explained — not dropped
        assert_eq!(first.problems.len(), 1, "{:?}", first.problems);
        assert_eq!(first.problems[0].path, PathBuf::from("Journals/Broken.md"));
        assert!(first.problems[0].why.contains("Journals/Broken.md"), "{first:?}");

        // D5: the default scene is the first scene by id (no Campaign.md yet)
        assert_eq!(first.default_scene().unwrap().id, "a-yarrow");

        // deleting a scene drops it from the index on the next scan
        std::fs::remove_file(dir.path().join("Scenes/A.md")).unwrap();
        let after = Vault::open(dir.path()).unwrap();
        assert!(after.scene("a-yarrow").is_none(), "the deleted scene is gone");
        assert_eq!(after.default_scene().unwrap().id, "b-shadowfen", "fallback is first by id");
    }

    #[test]
    fn campaign_md_names_the_default_scene_and_is_not_a_problem() {
        let dir = fixture_vault();
        std::fs::write(
            dir.path().join("Campaign.md"),
            "---\ndefault_scene: b-shadowfen\n---\n# The Grey Marches\n",
        )
        .unwrap();

        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(vault.default_scene().unwrap().id, "b-shadowfen");
        assert!(
            vault.problems.iter().all(|p| p.path != PathBuf::from("Campaign.md")),
            "Campaign.md is metadata, not a broken definition: {:?}",
            vault.problems
        );

        // a default_scene that does not exist falls back, loudly readable
        std::fs::write(dir.path().join("Campaign.md"), "---\ndefault_scene: missing-id\n---\n").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(vault.default_scene().unwrap().id, "a-yarrow");
    }

    #[test]
    fn duplicate_ids_are_a_vault_problem_naming_both_files() {
        let dir = fixture_vault();
        write_actor(&dir.path().join("Actors/Second.md"), "grimm-wedge", "A Rival Grimm");

        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(vault.actor("grimm-wedge").unwrap().name, "Grimm Wedge", "first in path order wins");
        let dup: Vec<&VaultProblem> = vault
            .problems
            .iter()
            .filter(|p| p.why.contains("duplicate id"))
            .collect();
        assert_eq!(dup.len(), 1, "{:?}", vault.problems);
        assert_eq!(dup[0].path, PathBuf::from("Actors/Second.md"), "this file's claim");
        assert!(
            dup[0].why.contains("Actors/Grimm.md"),
            "the problem names the other claimant: {}", dup[0].why
        );
    }

    #[test]
    fn the_path_guard_refuses_escapes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Scenes")).unwrap();
        std::fs::write(dir.path().join("Scenes/ok.md"), "x").unwrap();

        assert!(resolve(dir.path(), "Scenes/ok.md").is_some());
        assert!(resolve(dir.path(), "../outside.md").is_none());
        assert!(resolve(dir.path(), "Scenes/../../secret").is_none());
        assert!(resolve(dir.path(), "/etc/passwd").is_none());
        assert!(resolve(dir.path(), "").is_none());
        assert!(resolve(dir.path(), "Scenes").is_none(), "directories are not files");
        assert!(resolve(dir.path(), "Scenes/missing.md").is_none());
    }

    #[test]
    fn the_journal_lives_at_one_fixed_place() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Vault::journal_path(dir.path()),
            dir.path().join(".vtt").join("session.ndjson")
        );
    }

    // -- host-boundary validation (D14) --------------------------------------

    fn validated_vault() -> (tempfile::TempDir, Vault) {
        let dir = fixture_vault();
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    fn opened_state(vault: &Vault) -> State {
        let mut state = State::default();
        let scene_id = vault.default_scene().unwrap().id.clone();
        vtt_core::apply(&mut state, &Event::SceneOpened { scene: scene_id }).unwrap();
        state
    }

    #[test]
    fn events_are_validated_against_the_vault_and_map() {
        let (_dir, vault) = validated_vault();
        let state = opened_state(&vault);

        // an actor that does not exist is refused, in the GM's words
        let ghost = Event::TokenPlaced {
            token: "t1".into(),
            actor: "ghost-knight".into(),
            cell: (1, 1),
            hidden: false,
        };
        let err = validate_event(&vault, &state, &ghost).unwrap_err();
        assert!(err.contains("ghost-knight") && err.contains("not in the vault"), "{err}");

        // inside the map (16×12 cells at 70px) is accepted
        let ok = Event::TokenPlaced {
            token: "t1".into(),
            actor: "grimm-wedge".into(),
            cell: (15, 11),
            hidden: false,
        };
        assert!(validate_event(&vault, &state, &ok).is_ok());

        // a cell past the recorded map bounds is refused
        let past = Event::TokenPlaced {
            token: "t1".into(),
            actor: "grimm-wedge".into(),
            cell: (16, 3),
            hidden: false,
        };
        let err = validate_event(&vault, &state, &past).unwrap_err();
        assert!(err.contains("outside the map"), "{err}");

        // negative cells are refused before any map is even loaded
        let negative = Event::TokenPlaced {
            token: "t1".into(),
            actor: "grimm-wedge".into(),
            cell: (-1, 0),
            hidden: false,
        };
        assert!(validate_event(&vault, &state, &negative).unwrap_err().contains("start at 0"));

        // moves are bound-checked too
        let far = Event::TokenMoved { token: "t1".into(), to: (99, 99) };
        assert!(validate_event(&vault, &state, &far).is_err());

        // dice need no vault knowledge
        let roll = Event::DiceRolled { seed: 1, sides: 6, count: 1, modifier: 0 };
        assert!(validate_event(&vault, &state, &roll).is_ok());
    }

    #[test]
    fn scenes_without_map_size_skip_the_bounds_check() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Scenes")).unwrap();
        std::fs::write(
            dir.path().join("Scenes/A.md"),
            "---\ntype: scene\nid: a\nschema: 1\nname: A\nmap: m.webp\ngrid:\n  type: square\n  cell: 70\n---\n",
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let state = opened_state(&vault);
        let far = Event::TokenMoved { token: "t1".into(), to: (4000, 4000) };
        assert!(
            validate_event(&vault, &state, &far).is_ok(),
            "no map_size recorded — the host cannot know the bounds"
        );
    }
}
