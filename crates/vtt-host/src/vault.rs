//! Frontmatter splitting + definition parsing.
//!
//! Splitting is deliberately naive — the document must START with `---`
//! and the first subsequent line that is exactly `---` closes the block.
//! That matches Obsidian's behaviour, including its quirks, which is the
//! compatibility contract that matters more than YAML 1.2 pedantry here.

use crate::{HostError, Result};
use vtt_core::defs::{Actor, Definition, Scene};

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
}
