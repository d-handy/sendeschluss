//! Shows the Flimmer fields as glowing crystals that shrink while Hamsters harvest them.

use std::f32::consts::TAU;

use bevy::mesh::ConeAnchor;
use bevy::prelude::*;
use sim::flimmer::FlimmerCell;
use sim::map::Cell;

use crate::battle::{Battle, advance_battle};
use crate::main_menu::{FLIMMER, Screen};
use crate::outline::{DarkOutline, OutlinedMaterial};
use crate::terrain::noise::cell_noise;

/// Colours of the crystals, as in `tools/placeholders/models.py`.
const TONES: [Color; 3] = [
    FLIMMER,
    Color::srgb(0.86, 0.14, 0.66),
    Color::srgb(1.0, 0.50, 0.88),
];
/// Share of its colour that a crystal emits.
const GLOW: f32 = 0.9;

/// Height and radius of the smallest and the largest crystal of a full cell. Higher ones would hide soldiers.
const HEIGHT: (f32, f32) = (0.45, 0.95);
const RADIUS: (f32, f32) = (0.12, 0.20);
const LARGEST_LEAN_DEGREES: f32 = 12.0;

/// Light of a full field in lumens.
const FIELD_LIGHT: f32 = 200_000.0;
const FIELD_LIGHT_HEIGHT: f32 = 1.8;
/// How far the light of a field reaches beyond its cells.
const FIELD_LIGHT_MARGIN: f32 = 3.0;

pub struct FlimmerPlugin;

impl Plugin for FlimmerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_fields).add_systems(
            FixedUpdate,
            (resize_crystals, dim_fields)
                .after(advance_battle)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

#[derive(Component)]
struct Crystal {
    /// Place of its cell in [`Battle::flimmer`].
    index: usize,
    /// Transform while the cell is full.
    full: Transform,
}

impl Crystal {
    /// `share` is the amount in the cell compared to a full one.
    fn transform(&self, share: f32) -> Transform {
        self.full.with_scale(self.full.scale * share)
    }
}

/// Light above a group of connected cells, given by their places in [`Battle::flimmer`].
#[derive(Component)]
struct FieldLight(Vec<usize>);

fn spawn_fields(
    mut commands: Commands,
    battle: Res<Battle>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<OutlinedMaterial>>,
) {
    // All crystals share one mesh, which their transforms stretch, and three materials.
    let mesh = Cone::new(1.0, 1.0)
        .mesh()
        .resolution(5)
        .anchor(ConeAnchor::Base)
        .build()
        .with_duplicated_vertices()
        .with_computed_flat_normals();
    let mesh = meshes.add(mesh);
    let materials = TONES.map(|tone| {
        materials.add(OutlinedMaterial {
            base: StandardMaterial {
                base_color: tone,
                emissive: tone.to_linear() * GLOW,
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                ..default()
            },
            extension: DarkOutline::default(),
        })
    });

    let cells = battle.flimmer();
    for (index, flimmer) in cells.iter().enumerate() {
        for (full, tone) in crystals_in(flimmer.cell) {
            let crystal = Crystal { index, full };
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials[tone].clone()),
                crystal.transform(battle.flimmer_share(index)),
                crystal,
            ));
        }
    }
    for field in connected(cells) {
        let centres = field.iter().map(|&index| centre_of(cells[index].cell));
        let area = centres
            .map(|centre| Rect::from_center_size(centre, Vec2::ONE))
            .reduce(|area, cell| area.union(cell))
            .unwrap_or_default();
        commands.spawn((
            PointLight {
                color: FLIMMER,
                intensity: FIELD_LIGHT,
                range: area.half_size().length() + FIELD_LIGHT_MARGIN,
                ..default()
            },
            Transform::from_xyz(area.center().x, FIELD_LIGHT_HEIGHT, area.center().y),
            FieldLight(field),
        ));
    }
}

fn centre_of(cell: Cell) -> Vec2 {
    Vec2::new(cell.x.into(), cell.y.into()) + 0.5
}

/// Two or three crystals with the number of their tone. They depend only on the cell.
fn crystals_in(cell: Cell) -> impl Iterator<Item = (Transform, usize)> {
    let random = move |seed| cell_noise(cell.x.into(), cell.y.into(), seed);
    let count: u32 = if random(40) < 0.5 { 2 } else { 3 };
    (0..count).map(move |number| {
        let random = |seed| random(41 + 10 * number + seed);
        let foot = centre_of(cell) + 0.5 * (Vec2::new(random(0), random(1)) - 0.5);
        let height = HEIGHT.0.lerp(HEIGHT.1, random(2));
        let radius = RADIUS.0.lerp(RADIUS.1, random(3));
        let lean = random(4) * LARGEST_LEAN_DEGREES.to_radians();
        let direction = random(5) * TAU;
        let transform = Transform {
            translation: Vec3::new(foot.x, 0.0, foot.y),
            rotation: Quat::from_rotation_y(direction) * Quat::from_rotation_z(lean),
            scale: Vec3::new(radius, height, radius),
        };
        let tone = (random(6) * TONES.len() as f32) as usize;
        (transform, tone.min(TONES.len() - 1))
    })
}

/// Groups cells that touch each other, also at their corners.
fn connected(cells: &[FlimmerCell]) -> Vec<Vec<usize>> {
    let touch = |a: usize, b: usize| {
        let (a, b) = (cells[a].cell, cells[b].cell);
        a.x.abs_diff(b.x) <= 1 && a.y.abs_diff(b.y) <= 1
    };
    let mut left: Vec<usize> = (0..cells.len()).collect();
    let mut groups = Vec::new();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut next = 0;
        while next < group.len() {
            let current = group[next];
            let (neighbours, others): (Vec<usize>, Vec<usize>) =
                left.iter().partition(|&&index| touch(index, current));
            group.extend(neighbours);
            left = others;
            next += 1;
        }
        groups.push(group);
    }
    groups
}

fn resize_crystals(battle: Res<Battle>, mut crystals: Query<(&Crystal, &mut Transform)>) {
    for (crystal, mut transform) in &mut crystals {
        transform.set_if_neq(crystal.transform(battle.flimmer_share(crystal.index)));
    }
}

fn dim_fields(battle: Res<Battle>, mut lights: Query<(&FieldLight, &mut PointLight)>) {
    for (FieldLight(cells), mut light) in &mut lights {
        let shares = cells.iter().map(|&index| battle.flimmer_share(index));
        light.intensity = FIELD_LIGHT * shares.sum::<f32>() / cells.len() as f32;
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use sim::map::Map;

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};

    #[test]
    fn crystals_stand_in_their_cell_and_shrink_with_the_amount() {
        for x in 0..50 {
            let cell = Cell { x, y: 7 };
            let area = Rect::from_center_size(centre_of(cell), Vec2::ONE);
            for (full, _) in crystals_in(cell) {
                let radius = full.scale.x;
                let foot = full.translation.xz();
                assert!(area.inflate(-radius).contains(foot), "{cell}: {foot}");
                assert!(full.scale.y <= HEIGHT.1);

                let crystal = Crystal { index: 0, full };
                assert_eq!(crystal.transform(1.0), full);
                let half = crystal.transform(0.5);
                assert_eq!(half.scale, 0.5 * full.scale);
                assert_eq!(half.translation, full.translation);
                assert_eq!(crystal.transform(0.0).scale, Vec3::ZERO);
            }
        }
    }

    #[test]
    fn cells_that_touch_belong_to_the_same_field() {
        let cells = [(0, 0), (5, 0), (1, 1), (2, 1), (6, 0), (9, 9)].map(|cell| FlimmerCell {
            cell: cell.into(),
            amount: 1,
        });
        let mut fields = connected(&cells);
        for field in &mut fields {
            field.sort_unstable();
        }
        fields.sort();
        assert_eq!(fields, [vec![0, 2, 3], vec![1, 4], vec![5]]);
    }

    #[test]
    fn harvest_shrinks_crystals_and_dims_the_field() {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<OutlinedMaterial>>();
        let world = app.world_mut();
        world.run_system_once(spawn_fields).unwrap();

        let look = |world: &mut World| {
            world.run_system_once(resize_crystals).unwrap();
            world.run_system_once(dim_fields).unwrap();
            let mut crystals = world.query::<(&Crystal, &Transform)>();
            let smaller = crystals
                .iter(world)
                .filter(|(crystal, transform)| transform.scale.y < crystal.full.scale.y)
                .count();
            let light = world.query::<&PointLight>().single(world).unwrap();
            (smaller, light.intensity)
        };
        assert_eq!(look(world), (0, FIELD_LIGHT));

        // The Hamsters drive to the field without an order. This takes less than 30 seconds.
        for _ in 0..600 {
            world.run_system_once(advance_battle).unwrap();
        }
        let (smaller, light) = look(world);
        assert!(smaller > 0);
        assert!((0.0..FIELD_LIGHT).contains(&light), "{light}");
    }
}
