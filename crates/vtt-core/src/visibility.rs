//! 2D visibility polygons — the CPU half of the lighting pipeline.
//!
//! Given wall segments and a light origin, produce the polygon the light
//! can see (angular sweep over wall endpoints). Event-driven by design:
//! recompute when walls or light-carrying tokens change, never per frame —
//! per-frame soft shadows belong to the GPU radial shadow map
//! (docs/ARCHITECTURE.md §4). GM-authoritative: players receive fog state,
//! so the wasm target only needs this when client-side prediction lands.
//!
//! Pure f32 math, deterministic, no IO.

use crate::defs::Scene;
use serde::Serialize;

pub type Point = (f32, f32);
pub type Segment = (Point, Point);

/// Angular probe offset so wall corners are not clipped by their own
/// segments.
const ANGLE_EPS: f32 = 1e-4;

/// A light's field of view. `polygon: None` means unobstructed — the
/// renderer treats that as "everything within the radius is lit".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LightFov {
    pub id: String,
    pub pos: Point,
    pub cell_radius: u32,
    pub polygon: Option<Vec<Point>>,
}

/// Visibility polygon around `origin`, clamped to `radius`.
pub fn visibility_polygon(walls: &[Segment], origin: Point, radius: f32) -> Option<Vec<Point>> {
    if walls.is_empty() {
        return None;
    }

    // Candidate angles: every wall endpoint, probed at ±ε. No distance
    // filtering — a far endpoint can still be the silhouette corner that
    // shadows part of the radius. Cost is O(3·walls²) intersection tests
    // per light; fine at tabletop scale, spatial-hash territory later.
    let mut angles: Vec<f32> = Vec::new();
    for (a, b) in walls {
        for p in [a, b] {
            let base = angle_from(origin, *p);
            angles.push(base - ANGLE_EPS);
            angles.push(base);
            angles.push(base + ANGLE_EPS);
        }
    }
    angles.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));

    let mut points: Vec<Point> = Vec::with_capacity(angles.len());
    for &angle in &angles {
        let dir = (angle.cos(), angle.sin());
        let t = nearest_hit(walls, origin, dir, radius);
        points.push((origin.0 + dir.0 * t, origin.1 + dir.1 * t));
    }
    Some(points)
}

/// Per-light fields of view for a scene. Attached lights are skipped for
/// now: their position comes from live token state, not the file.
pub fn scene_light_fov(scene: &Scene) -> Vec<LightFov> {
    let walls: Vec<Segment> = scene
        .walls
        .iter()
        .map(|w| (to_point(w.a), to_point(w.b)))
        .collect();
    scene
        .lights
        .iter()
        .filter(|light| light.attached.is_none())
        .map(|light| {
            let pos = (light.pos.0 as f32, light.pos.1 as f32);
            let radius = light.cell_radius as f32 * scene.grid.cell as f32;
            LightFov {
                id: light.id.clone(),
                pos,
                cell_radius: light.cell_radius,
                polygon: visibility_polygon(&walls, pos, radius),
            }
        })
        .collect()
}

fn to_point(p: (u32, u32)) -> Point {
    (p.0 as f32, p.1 as f32)
}

fn angle_from(origin: Point, p: Point) -> f32 {
    (p.1 - origin.1).atan2(p.0 - origin.0)
}

/// Distance along the ray to the closest wall hit, capped at `radius`.
fn nearest_hit(walls: &[Segment], origin: Point, dir: Point, radius: f32) -> f32 {
    let mut best = radius;
    for (a, b) in walls {
        if let Some(t) = ray_segment(origin, dir, *a, *b) {
            if t > 1e-6 && t < best {
                best = t;
            }
        }
    }
    best
}

/// Ray `origin + t·dir` against segment `a..b` → parameter `t`, or `None`.
fn ray_segment(origin: Point, dir: Point, a: Point, b: Point) -> Option<f32> {
    let ex = b.0 - a.0;
    let ey = b.1 - a.1;
    // denom = dir × edge
    let denom = dir.0 * ey - dir.1 * ex;
    if denom.abs() < 1e-9 {
        return None; // parallel — no unique intersection
    }
    let qx = a.0 - origin.0;
    let qy = a.1 - origin.1;
    let t = (qx * ey - qy * ex) / denom; // along the ray
    let u = (qx * dir.1 - qy * dir.0) / denom; // along the edge
    if t > 1e-6 && (0.0..=1.0).contains(&u) {
        Some(t)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(ax: f32, ay: f32, bx: f32, by: f32) -> Segment {
        ((ax, ay), (bx, by))
    }

    fn room() -> Vec<Segment> {
        vec![
            seg(0.0, 0.0, 100.0, 0.0),
            seg(100.0, 0.0, 100.0, 100.0),
            seg(100.0, 100.0, 0.0, 100.0),
            seg(0.0, 100.0, 0.0, 0.0),
        ]
    }

    #[test]
    fn no_walls_is_unobstructed() {
        assert_eq!(visibility_polygon(&[], (50.0, 50.0), 100.0), None);
    }

    #[test]
    fn closed_room_polygon_reaches_its_corners() {
        let poly = visibility_polygon(&room(), (50.0, 50.0), 1.0e6).unwrap();
        assert_eq!(poly.len(), 24, "4 walls × 2 endpoints × 3 probe angles");
        for corner in [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)] {
            let hit = poly
                .iter()
                .any(|(x, y)| (x - corner.0).abs() < 0.5 && (y - corner.1).abs() < 0.5);
            assert!(hit, "corner {corner:?} missing from {poly:?}");
        }
        // nothing leaks outside the room
        assert!(poly
            .iter()
            .all(|(x, y)| (0.0..=100.0).contains(x) && (0.0..=100.0).contains(y)));
    }

    #[test]
    fn doorway_lets_light_through() {
        // east wall split, leaving a gap at y ∈ [40, 60]
        let mut walls = room();
        walls.retain(|s| *s != seg(100.0, 0.0, 100.0, 100.0));
        walls.push(seg(100.0, 0.0, 100.0, 40.0));
        walls.push(seg(100.0, 60.0, 100.0, 100.0));

        let poly = visibility_polygon(&walls, (50.0, 50.0), 1.0e6).unwrap();
        // light escapes east through the gap
        assert!(
            poly.iter().any(|(x, _)| *x > 150.0),
            "no ray escaped the doorway: {poly:?}"
        );
        // the gap's jambs are visible as polygon vertices
        for jamb in [(100.0, 40.0), (100.0, 60.0)] {
            let hit = poly
                .iter()
                .any(|(x, y)| (x - jamb.0).abs() < 0.5 && (y - jamb.1).abs() < 0.5);
            assert!(hit, "jamb {jamb:?} missing: {poly:?}");
        }
    }

    #[test]
    fn radius_clamps_the_polygon() {
        let walls = vec![seg(100.0, 0.0, 100.0, 100.0)];
        let poly = visibility_polygon(&walls, (0.0, 50.0), 50.0).unwrap();
        for (x, y) in &poly {
            let d = ((x - 0.0).powi(2) + (y - 50.0).powi(2)).sqrt();
            assert!(d <= 50.0 + 1e-2, "point ({x},{y}) beyond radius: {d}");
        }
    }

    #[test]
    fn scene_fov_skips_attached_lights() {
        use crate::defs::*;
        let scene = Scene {
            id: "t".into(),
            schema: SCHEMA_VERSION,
            name: "t".into(),
            map: "m".into(),
            grid: Grid { kind: GridType::Square, cell: 70, origin: (0, 0) },
            walls: vec![Wall { a: (0, 0), b: (700, 0), kind: WallKind::Wall, closed: false }],
            lights: vec![
                Light {
                    id: "free".into(),
                    pos: (350, 350),
                    cell_radius: 6,
                    color: "#fff".into(),
                    intensity: 1.0,
                    flicker: false,
                    attached: None,
                },
                Light {
                    id: "held".into(),
                    pos: (0, 0),
                    cell_radius: 6,
                    color: "#fff".into(),
                    intensity: 1.0,
                    flicker: false,
                    attached: Some("[[Grimm Wedge]]".into()),
                },
            ],
            ..Default::default()
        };
        let fovs = scene_light_fov(&scene);
        assert_eq!(fovs.len(), 1, "attached lights are skipped");
        assert_eq!(fovs[0].id, "free");
        // radius converted through the grid scale: 6 cells × 70 px = 420
        assert!(fovs[0]
            .polygon
            .as_ref()
            .unwrap()
            .iter()
            .all(|(x, y)| distance((350.0, 350.0), (*x, *y)) <= 420.0 + 1e-2));
    }

    fn distance(a: Point, b: Point) -> f32 {
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }
}
