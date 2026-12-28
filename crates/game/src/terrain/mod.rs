//! Builds the visible terrain from the map.

mod canal;
mod details;
mod ground_texture;
mod mesh_builder;
pub mod noise;
mod props;
pub mod roads;
mod woods;

use bevy::prelude::*;
use sim::map::{Map, Terrain};

use self::canal::CanalOutline;
use self::details::Details;
use self::mesh_builder::MeshBuilder;
use self::noise::cell_noise;
use self::roads::Roads;
use crate::outline::{DarkOutline, OutlinedMaterial};

const CANAL_DEPTH: f32 = 0.75;
/// How far a bridge deck reaches onto the banks.
const DECK_OVERLAP: f32 = 1.0;
const PARAPET_WIDTH: f32 = 0.3;
const PARAPET_HEIGHT: f32 = 0.42;
const LAMP_HEIGHT: f32 = 2.3;

pub struct TerrainPlugin {
    pub map: Map,
}

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TerrainMap(self.map.clone()))
            .add_systems(Startup, spawn_terrain)
            .add_systems(Update, details::clear_building_sites);
    }
}

#[derive(Resource)]
struct TerrainMap(Map);

fn spawn_terrain(
    mut commands: Commands,
    map: Res<TerrainMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut outlined_materials: ResMut<Assets<OutlinedMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let map = &map.0;
    let outline = CanalOutline::new(map);
    let bridges = find_bridges(map);
    let roads = Roads::new(map);

    let mut ground = MeshBuilder::new(map);
    let mut water = MeshBuilder::new(map);
    let mut coloured = MeshBuilder::new(map);
    canal::add_ground(&mut ground, map, &outline);
    canal::add_water(&mut water, map, CANAL_DEPTH);
    canal::add_walls(&mut coloured, map, &outline, CANAL_DEPTH);
    add_rocks(&mut coloured, map);
    woods::add_trees(&mut coloured, map);
    props::add_props(&mut coloured, map);
    for bridge in &bridges {
        add_bridge(&mut ground, &mut coloured, *bridge);
    }

    let matt = StandardMaterial {
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    };
    let ground_texture = ground_texture::paint_ground(map, &outline, &bridges, &roads);
    let water_texture = ground_texture::paint_water(map);
    for (mesh, texture) in [(ground, ground_texture), (water, water_texture)] {
        commands.spawn((
            Mesh3d(meshes.add(mesh.build())),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color_texture: Some(images.add(texture)),
                ..matt.clone()
            })),
        ));
    }
    let outlined = outlined_materials.add(OutlinedMaterial {
        base: matt,
        extension: DarkOutline::default(),
    });
    commands.spawn((
        Mesh3d(meshes.add(coloured.build())),
        MeshMaterial3d(outlined.clone()),
    ));
    let details = Details::new(map, &outline, &roads);
    commands.spawn((
        Mesh3d(meshes.add(details.mesh(map))),
        MeshMaterial3d(outlined),
        details,
    ));

    let lamp_colour = LinearRgba::rgb(1.0, 0.45, 0.10);
    let lamp_head = meshes.add(Cuboid::new(0.32, 0.07, 0.2));
    let lamp_glow = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: lamp_colour * 25.0,
        ..default()
    });
    for lamp in bridges.iter().flat_map(|bridge| lamp_positions(*bridge)) {
        commands.spawn((
            Mesh3d(lamp_head.clone()),
            MeshMaterial3d(lamp_glow.clone()),
            Transform::from_translation(lamp),
            children![(
                PointLight {
                    color: lamp_colour.into(),
                    intensity: 150_000.0,
                    range: 5.4,
                    ..default()
                },
                Transform::from_xyz(0.0, -0.3, 0.0),
            )],
        ));
    }

    let warning_light = meshes.add(Cuboid::new(0.22, 0.22, 0.22));
    let warning_glow = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(1.0, 0.05, 0.03) * 12.0,
        ..default()
    });
    for light in props::mast_lights(map) {
        commands.spawn((
            Mesh3d(warning_light.clone()),
            MeshMaterial3d(warning_glow.clone()),
            Transform::from_translation(light),
        ));
    }
}

/// Returns the smallest rectangle around each group of connected bridge cells. The bridges run from north to south.
fn find_bridges(map: &Map) -> Vec<Rect> {
    let mut seen = vec![false; map.width() * map.height()];
    let mut bridges = Vec::new();
    for start_y in 0..map.height() {
        for start_x in 0..map.width() {
            let mut bounds: Option<URect> = None;
            let mut open = vec![(start_x, start_y)];
            while let Some((x, y)) = open.pop() {
                if map.terrain(x, y) != Some(Terrain::Bridge) || seen[y * map.width() + x] {
                    continue;
                }
                seen[y * map.width() + x] = true;
                let cell = URect::new(x as u32, y as u32, x as u32 + 1, y as u32 + 1);
                bounds = Some(bounds.map_or(cell, |bounds| bounds.union(cell)));
                open.extend([(x + 1, y), (x, y + 1)]);
                open.extend(x.checked_sub(1).map(|x| (x, y)));
                open.extend(y.checked_sub(1).map(|y| (x, y)));
            }
            bridges.extend(bounds.map(|bounds| bounds.as_rect()));
        }
    }
    bridges
}

/// Area of the road surface, including the part on the banks.
fn deck(bridge: Rect) -> Rect {
    Rect::from_corners(
        bridge.min - Vec2::Y * DECK_OVERLAP,
        bridge.max + Vec2::Y * DECK_OVERLAP,
    )
}

fn add_bridge(ground: &mut MeshBuilder, coloured: &mut MeshBuilder, bridge: Rect) {
    let concrete = Color::srgb(0.62, 0.63, 0.62);
    let steel = Color::srgb(0.32, 0.34, 0.37);
    let deck = deck(bridge);
    // Slightly above the ground, because both surfaces overlap on the banks.
    let corner = |x: f32, z: f32| Vec3::new(x, 0.02, z);
    ground.quad(
        [
            corner(deck.min.x, deck.min.y),
            corner(deck.max.x, deck.min.y),
            corner(deck.max.x, deck.max.y),
            corner(deck.min.x, deck.max.y),
        ],
        Vec3::Y,
        Color::WHITE,
    );
    for x in [deck.min.x, deck.max.x] {
        coloured.cuboid(
            Vec3::new(x, PARAPET_HEIGHT / 2.0, deck.center().y),
            Vec3::new(PARAPET_WIDTH, PARAPET_HEIGHT, deck.height()),
            concrete,
        );
    }
    for lamp in lamp_positions(bridge) {
        let to_edge = if lamp.x < bridge.center().x {
            -0.35
        } else {
            0.35
        };
        coloured.cuboid(
            Vec3::new(lamp.x + to_edge, LAMP_HEIGHT / 2.0, lamp.z),
            Vec3::new(0.12, LAMP_HEIGHT, 0.12),
            steel,
        );
        coloured.cuboid(
            lamp + Vec3::new(to_edge / 2.0, 0.09, 0.0),
            Vec3::new(0.6, 0.1, 0.2),
            steel,
        );
    }
}

/// Positions of the lamp heads at the four corners of a bridge.
fn lamp_positions(bridge: Rect) -> [Vec3; 4] {
    let inset = Vec2::new(0.6, 0.0);
    let Rect { min, max } = Rect::from_corners(bridge.min + inset, bridge.max - inset);
    [
        (min.x, min.y),
        (max.x, min.y),
        (min.x, max.y),
        (max.x, max.y),
    ]
    .map(|(x, z)| Vec3::new(x, LAMP_HEIGHT, z))
}

/// Share of rock in the 3 × 3 cells around a point.
fn rock_share(map: &Map, point: Vec2) -> f32 {
    let (x, y) = (point.x as usize, point.y as usize);
    let rocks = (y.saturating_sub(1)..=y + 1)
        .flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (x, y)))
        .filter(|&(x, y)| map.terrain(x, y) == Some(Terrain::Rock))
        .count();
    rocks as f32 / 9.0
}

fn add_rocks(mesh: &mut MeshBuilder, map: &Map) {
    let is_rock = |x: i32, y: i32| {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return false;
        };
        map.terrain(x, y) == Some(Terrain::Rock)
    };
    // Neighbouring cells share their corners, so a group of rock cells becomes one massif.
    let corner = |x: i32, y: i32| {
        let inside =
            is_rock(x - 1, y - 1) && is_rock(x, y - 1) && is_rock(x - 1, y) && is_rock(x, y);
        let random = cell_noise(x, y, 1);
        let height = if inside {
            1.9 + 0.9 * random
        } else {
            0.8 + 0.5 * random
        };
        Vec3::new(
            x as f32 + 0.4 * (cell_noise(x, y, 2) - 0.5),
            height,
            y as f32 + 0.4 * (cell_noise(x, y, 3) - 0.5),
        )
    };
    for y in 0..map.height() as i32 {
        for x in 0..map.width() as i32 {
            if !is_rock(x, y) {
                continue;
            }
            let grey = 0.43 + 0.06 * cell_noise(x, y, 4);
            let colour = Color::srgb(grey * 1.04, grey, grey * 0.94);
            let top = [
                corner(x, y),
                corner(x + 1, y),
                corner(x + 1, y + 1),
                corner(x, y + 1),
            ];
            mesh.triangle([top[0], top[1], top[2]], Vec3::Y, colour);
            mesh.triangle([top[0], top[2], top[3]], Vec3::Y, colour);

            let sides = [
                (0, 1, IVec2::NEG_Y),
                (1, 2, IVec2::X),
                (2, 3, IVec2::Y),
                (3, 0, IVec2::NEG_X),
            ];
            for (from, to, side) in sides {
                if is_rock(x + side.x, y + side.y) {
                    continue;
                }
                let foot = |point: Vec3| point.with_y(0.0);
                mesh.quad(
                    [foot(top[from]), foot(top[to]), top[to], top[from]],
                    Vec3::new(side.x as f32, 0.0, side.y as f32),
                    colour,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_bridge_once() {
        let map = Map::from_ron(r#"(terrain: ["..==..=", "~~==~~=", "...=..."])"#).unwrap();

        assert_eq!(
            find_bridges(&map),
            [Rect::new(2.0, 0.0, 4.0, 3.0), Rect::new(6.0, 0.0, 7.0, 2.0)]
        );
    }

    #[test]
    fn rock_stays_within_half_a_cell_of_its_cells() {
        let map = Map::from_ron(r##"(terrain: ["....", ".##.", "...."])"##).unwrap();
        let mut mesh = MeshBuilder::new(&map);
        add_rocks(&mut mesh, &map);

        assert!(!mesh.positions().is_empty());
        for position in mesh.positions() {
            assert!((0.5..=3.5).contains(&position.x), "{position}");
            assert!((0.5..=2.5).contains(&position.z), "{position}");
        }
    }
}
