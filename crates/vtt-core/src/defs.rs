//! Campaign definitions — the typed shape of YAML frontmatter on vault
//! files. Data-only: no YAML parsing here (that is vtt-host's job, keeping
//! this crate IO-free), just serde. These are the types the renderer and
//! the ruleset packages consume.
//!
//! Field layout mirrors docs/ARCHITECTURE.md §2. The engine reads `core`
//! on actors; `system` stays opaque and belongs to the ruleset package.
//! Frontmatter may carry extra keys the engine ignores — Obsidian users
//! own those files.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const SCHEMA_VERSION: u32 = 1;

/// Map-space pixel coordinates (u32 tuples in YAML: `a: [140, 70]`).
pub type Px = u32;
/// Distances measured in grid cells.
pub type Cells = u32;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GridType {
    #[default]
    None,
    Square,
    HexPointy,
    HexFlat,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WallKind {
    #[default]
    Wall,
    Door,
    Window,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FogMode {
    #[default]
    Off,
    Revealed,
    Explored,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VisionMode {
    #[default]
    Normal,
    Darkvision,
    Blindsight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TokenSize {
    #[default]
    Medium,
    Large,
    Huge,
    Gargantuan,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grid {
    /// YAML key is `type` — a Rust reserved word.
    #[serde(rename = "type")]
    pub kind: GridType,
    /// Pixels per cell in map space.
    #[serde(default)]
    pub cell: u32,
    /// Map-space pixel of cell (0,0)'s corner.
    #[serde(default)]
    pub origin: (Px, Px),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub a: (Px, Px),
    pub b: (Px, Px),
    #[serde(default)]
    pub kind: WallKind,
    /// Doors only: whether the passage is blocked right now.
    #[serde(default)]
    pub closed: bool,
}

fn default_light_color() -> String {
    "#ffffff".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub id: String,
    pub pos: (Px, Px),
    pub cell_radius: Cells,
    #[serde(default = "default_light_color")]
    pub color: String,
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    #[serde(default)]
    pub flicker: bool,
    /// `[[Actor Name]]` wikilink — the light rides that token.
    #[serde(default)]
    pub attached: Option<String>,
}

fn default_intensity() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fog {
    #[serde(default)]
    pub mode: FogMode,
    #[serde(default)]
    pub mask: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub id: String,
    pub pos: (Px, Px),
    pub label: String,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Audio {
    #[serde(default)]
    pub ambient: Option<String>,
    #[serde(default = "default_volume")]
    pub volume: f32,
}

fn default_volume() -> f32 {
    0.5
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub map: String,
    #[serde(default)]
    pub map_source: Option<String>,
    #[serde(default)]
    pub grid: Grid,
    #[serde(default)]
    pub walls: Vec<Wall>,
    #[serde(default)]
    pub lights: Vec<Light>,
    #[serde(default)]
    pub fog: Fog,
    #[serde(default)]
    pub pins: Vec<Pin>,
    #[serde(default)]
    pub audio: Option<Audio>,
}

impl Scene {
    /// Cheap structural validation. Reported like a compiler error by
    /// `vtt doctor`, never as a stack trace.
    pub fn validate(&self) -> Result<(), String> {
        if self.grid.kind != GridType::None && self.grid.cell == 0 {
            return Err("grid.cell must be > 0 when a grid type is set".into());
        }
        for w in &self.walls {
            if w.a == w.b {
                return Err(format!("degenerate wall (a == b == {:?})", w.a));
            }
        }
        let mut seen = BTreeSet::new();
        for light in &self.lights {
            if !seen.insert(light.id.as_str()) {
                return Err(format!("duplicate light id `{}`", light.id));
            }
            if light.cell_radius == 0 {
                return Err(format!("light `{}` needs cell_radius >= 1", light.id));
            }
            if !(0.0..=1.0).contains(&light.intensity) {
                return Err(format!(
                    "light `{}` intensity {} outside 0..=1",
                    light.id, light.intensity
                ));
            }
        }
        if self.fog.mode == FogMode::Explored && self.fog.mask.is_none() {
            return Err("fog.mode `explored` needs a mask path".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActorKind {
    #[default]
    Pc,
    Npc,
    Monster,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vision {
    pub range: Cells,
    #[serde(default)]
    pub mode: VisionMode,
    #[serde(default)]
    pub tint: Option<String>,
}

/// The ONLY actor fields the engine reads. Everything system-specific is
/// `system`, validated and rendered by the named ruleset package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActorCore {
    pub hp: i32,
    pub max_hp: i32,
    pub ac: i32,
    /// Feet — converted through the scene's grid scale at render time.
    pub speed: i32,
    pub vision: Vision,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    pub name: String,
    pub kind: ActorKind,
    pub token: String,
    #[serde(default)]
    pub token_size: TokenSize,
    pub core: ActorCore,
    /// Opaque system payload. Parsed into JSON Value here so core needs no
    /// YAML dep; the ruleset package gives it a schema.
    #[serde(default)]
    pub system: Option<serde_json::Value>,
    #[serde(default)]
    pub conditions: Vec<String>,
}

impl Actor {
    pub fn validate(&self) -> Result<(), String> {
        if self.core.max_hp < 1 {
            return Err(format!("max_hp {} below 1", self.core.max_hp));
        }
        if self.core.hp < 0 {
            return Err("hp below 0".into());
        }
        if self.token.is_empty() {
            return Err("token image path is empty".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Definition {
    Scene(Scene),
    Actor(Actor),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_validation_catches_structural_errors() {
        let mut scene = Scene {
            name: "X".into(),
            map: "assets/maps/x.webp".into(),
            ..Default::default()
        };
        scene.grid.kind = GridType::Square;
        assert!(scene.validate().is_err(), "square grid with cell 0 must fail");

        scene.grid.cell = 70;
        scene.fog.mode = FogMode::Explored;
        assert!(scene.validate().is_err(), "explored fog without mask must fail");

        scene.fog.mask = Some("assets/derived/x.fog.png".into());
        scene.lights = vec![
            Light {
                id: "a".into(),
                pos: (1, 1),
                cell_radius: 6,
                color: "#fff".into(),
                intensity: 0.8,
                flicker: false,
                attached: None,
            },
            Light {
                id: "a".into(),
                pos: (2, 2),
                cell_radius: 6,
                color: "#fff".into(),
                intensity: 0.8,
                flicker: false,
                attached: None,
            },
        ];
        assert!(scene.validate().is_err(), "duplicate light ids must fail");
        scene.lights.remove(1);
        assert!(scene.validate().is_ok());
    }

    #[test]
    fn actor_validation() {
        let actor = Actor {
            name: "Grimm Wedge".into(),
            kind: ActorKind::Pc,
            token: "assets/tokens/grimm.png".into(),
            token_size: TokenSize::Medium,
            core: ActorCore {
                hp: 34,
                max_hp: 40,
                ac: 16,
                speed: 30,
                vision: Vision { range: 6, mode: VisionMode::Darkvision, tint: None },
            },
            system: None,
            conditions: vec![],
        };
        assert!(actor.validate().is_ok());
        assert_eq!(
            ActorKind::default(),
            ActorKind::Pc,
            "missing kind defaults to pc"
        );
    }

    #[test]
    fn enums_round_trip_kebab_case() {
        assert_eq!(
            serde_json::to_string(&GridType::HexPointy).unwrap(),
            r#""hex-pointy""#
        );
        assert_eq!(serde_json::to_string(&WallKind::Door).unwrap(), r#""door""#);
    }
}
