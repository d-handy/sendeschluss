//! Conifers on the wood cells.

use std::f32::consts::TAU;

use bevy::prelude::*;
use sim::map::{Map, Terrain};

use super::mesh_builder::MeshBuilder;
use super::noise::{cell_noise, smooth_noise};

/// Share of the wood cells with a tree. The gaps keep soldiers visible.
const DENSITY: f32 = 0.8;

pub fn add_trees(mesh: &mut MeshBuilder, map: &Map) {
    for y in 0..map.height() {
        for x in 0..map.width() {
            let random = |seed| cell_noise(x as i32, y as i32, seed);
            if map.terrain(x, y) != Some(Terrain::Wood) || random(31) > DENSITY {
                continue;
            }
            let in_cell = Vec2::new(random(32), random(33));
            let foot = Vec2::new(x as f32, y as f32) + 0.25 + 0.5 * in_cell;
            add_tree(mesh, foot, 0.65 + 0.3 * random(34), random(35));
        }
    }
}

/// Adds a trunk below two cones. `size` 1 is a tree of 1.8 cells.
fn add_tree(mesh: &mut MeshBuilder, foot: Vec2, size: f32, random: f32) {
    let at = |height: f32| Vec3::new(foot.x, height * size, foot.y);
    mesh.cuboid(
        at(0.22),
        Vec3::new(0.14, 0.45 * size, 0.14),
        Color::srgb(0.25, 0.19, 0.13),
    );
    let green = Vec3::new(0.14, 0.26, 0.18).lerp(Vec3::new(0.22, 0.36, 0.21), random);
    for (bottom, top, radius, turn, brightness) in
        [(0.35, 1.35, 0.62, 0.0, 1.0), (0.95, 1.80, 0.46, 0.08, 1.12)]
    {
        mesh.cone(
            [at(bottom), at(top)],
            radius * size,
            (random + turn) * TAU,
            Color::srgb_from_array((green * brightness).to_array()),
        );
    }
}

/// Whether the dark ground below the trees covers this point. Its edge is irregular and not bound to the cells.
pub fn is_forest_floor(map: &Map, point: Vec2) -> bool {
    let shift = |seed| 1.2 * (smooth_noise(point.x * 1.4, point.y * 1.4, seed) - 0.5);
    let point = point + Vec2::new(shift(36), shift(37));
    // Negative numbers become 0.
    map.terrain(point.x as usize, point.y as usize) == Some(Terrain::Wood)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_stand_only_in_the_woods() {
        let map = Map::from_ron(
            r#"(terrain: ["........", "........", "..TTTT..", "..TTTT..", "........"])"#,
        )
        .unwrap();
        let mut mesh = MeshBuilder::new(&map);
        add_trees(&mut mesh, &map);

        assert!(!mesh.positions().is_empty());
        for position in mesh.positions() {
            // Branches may reach half a cell beyond the edge.
            assert!((1.5..=6.5).contains(&position.x), "{position}");
            assert!((1.5..=4.5).contains(&position.z), "{position}");
        }
    }
}
