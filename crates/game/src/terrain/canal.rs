//! The canal bed: a smooth outline around the water cells, with vertical walls down to the water.

use bevy::prelude::*;
use sim::map::{Map, Terrain};

use super::mesh_builder::MeshBuilder;
use crate::pixel_view::CAMERA_PITCH_DEGREES;

/// Edge length of the squares that approximate the outline, in cells.
const STEP: f32 = 0.5;
const BLUR_CELLS: f32 = 0.8;

/// Smoothed share of canal around a point, from 0 (dry) to 1 (canal).
pub struct CanalOutline {
    width: usize,
    height: usize,
    /// One value for the centre of each cell.
    wetness: Vec<f32>,
}

impl CanalOutline {
    /// Wetness at the edge of the canal.
    pub const EDGE: f32 = 0.5;

    pub fn new(map: &Map) -> Self {
        let (width, height) = (map.width(), map.height());
        let is_canal = |x: usize, y: usize| {
            matches!(map.terrain(x, y), Some(Terrain::Water | Terrain::Bridge))
        };
        let wetness = (0..width * height)
            .map(|i| f32::from(u8::from(is_canal(i % width, i / width))))
            .collect();
        let mut outline = Self {
            width,
            height,
            wetness,
        };
        outline.blur(1, 0);
        outline.blur(0, 1);
        outline
    }

    fn blur(&mut self, step_x: i32, step_y: i32) {
        let radius = (BLUR_CELLS * 3.0) as i32;
        let weights: Vec<f32> = (-radius..=radius)
            .map(|i| (-0.5 * (i as f32 / BLUR_CELLS).powi(2)).exp())
            .collect();
        let sum: f32 = weights.iter().sum();
        self.wetness = (0..self.width * self.height)
            .map(|i| {
                let (x, y) = ((i % self.width) as i32, (i / self.width) as i32);
                (-radius..=radius)
                    .zip(&weights)
                    .map(|(offset, weight)| {
                        weight * self.at_cell(x + offset * step_x, y + offset * step_y)
                    })
                    .sum::<f32>()
                    / sum
            })
            .collect();
    }

    /// Cells outside the map repeat the value at its border.
    fn at_cell(&self, x: i32, y: i32) -> f32 {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        let y = y.clamp(0, self.height as i32 - 1) as usize;
        self.wetness[y * self.width + x]
    }

    pub fn wetness(&self, point: Vec2) -> f32 {
        let point = point - 0.5;
        let cell = point.floor();
        let t = point - cell;
        let (x, y) = (cell.x as i32, cell.y as i32);
        let row = |y: i32| self.at_cell(x, y) * (1.0 - t.x) + self.at_cell(x + 1, y) * t.x;
        row(y) * (1.0 - t.y) + row(y + 1) * t.y
    }
}

/// The dry part of one square. `on_edge` marks the points that lie on the edge of the canal.
struct DryPolygon {
    points: Vec<Vec2>,
    on_edge: Vec<bool>,
}

fn dry_polygons(map: &Map, outline: &CanalOutline) -> Vec<DryPolygon> {
    let columns = (map.width() as f32 / STEP) as usize;
    let rows = (map.height() as f32 / STEP) as usize;
    let mut polygons = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let corners = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| {
                let point = Vec2::new((column + x) as f32, (row + y) as f32) * STEP;
                (point, outline.wetness(point) - CanalOutline::EDGE)
            });
            let mut polygon = DryPolygon {
                points: Vec::new(),
                on_edge: Vec::new(),
            };
            for i in 0..4 {
                let (from, from_value) = corners[i];
                let (to, to_value) = corners[(i + 1) % 4];
                if from_value <= 0.0 {
                    polygon.points.push(from);
                    polygon.on_edge.push(false);
                }
                if (from_value <= 0.0) != (to_value <= 0.0) {
                    let t = from_value / (from_value - to_value);
                    polygon.points.push(from.lerp(to, t));
                    polygon.on_edge.push(true);
                }
            }
            if !polygon.points.is_empty() {
                polygons.push(polygon);
            }
        }
    }
    polygons
}

pub fn add_ground(mesh: &mut MeshBuilder, map: &Map, outline: &CanalOutline) {
    for polygon in dry_polygons(map, outline) {
        let points: Vec<Vec3> = polygon.points.iter().map(|p| p.extend(0.0).xzy()).collect();
        mesh.polygon(&points, Vec3::Y, Color::WHITE);
    }
}

/// Adds one surface below the whole map. The ground hides it everywhere but in the canal.
pub fn add_water(mesh: &mut MeshBuilder, map: &Map, depth: f32) {
    let (width, height) = (map.width() as f32, map.height() as f32);
    // Seen from the pitched camera, the lower surface lies too far south and would show below the edge of the map.
    let north = depth / CAMERA_PITCH_DEGREES.to_radians().tan();
    mesh.quad(
        [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)]
            .map(|(x, z)| Vec3::new(x, -depth, z - north)),
        Vec3::Y,
        Color::WHITE,
    );
}

pub fn add_walls(mesh: &mut MeshBuilder, map: &Map, outline: &CanalOutline, depth: f32) {
    let concrete = Color::srgb(0.40, 0.41, 0.41);
    for polygon in dry_polygons(map, outline) {
        let count = polygon.points.len();
        let centre = polygon.points.iter().sum::<Vec2>() / count as f32;
        for i in 0..count {
            let next = (i + 1) % count;
            if !(polygon.on_edge[i] && polygon.on_edge[next]) {
                continue;
            }
            let (from, to) = (polygon.points[i], polygon.points[next]);
            let towards_water = from.midpoint(to) - centre;
            mesh.quad(
                [(from, 0.0), (to, 0.0), (to, -depth), (from, -depth)]
                    .map(|(point, y)| Vec3::new(point.x, y, point.y)),
                Vec3::new(towards_water.x, 0.0, towards_water.y),
                concrete,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANOEVER: &str = include_str!("../../../../assets/maps/manoever.ron");
    const TRAINING_GROUND: &str = include_str!("../../../../assets/maps/truppenuebungsplatz.ron");

    #[test]
    fn outline_agrees_with_every_cell_centre() {
        for (name, text) in [
            ("manoever", MANOEVER),
            ("truppenuebungsplatz", TRAINING_GROUND),
        ] {
            let map = Map::from_ron(text).unwrap();
            let outline = CanalOutline::new(&map);

            for y in 0..map.height() {
                for x in 0..map.width() {
                    let centre = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let is_wet = outline.wetness(centre) > CanalOutline::EDGE;
                    let is_canal =
                        matches!(map.terrain(x, y), Some(Terrain::Water | Terrain::Bridge));
                    assert_eq!(is_wet, is_canal, "{name}, cell ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn walls_face_the_water() {
        let map = Map::from_ron(
            r#"(terrain: ["......", "......", "......", "~~~~~~", "~~~~~~", "~~~~~~"])"#,
        )
        .unwrap();
        let mut mesh = MeshBuilder::new(&map);
        add_walls(&mut mesh, &map, &CanalOutline::new(&map), 1.0);

        assert!(!mesh.normals().is_empty());
        for normal in mesh.normals() {
            assert!(normal.abs_diff_eq(Vec3::Z, 1e-3), "{normal}");
        }
    }
}
