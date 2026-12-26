//! Shows the units of the simulation and moves them smoothly between its steps.

use std::f32::consts::{PI, TAU};

use bevy::gltf::GltfMaterialName;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use sim::simulation::{Position, UnitId};
use sim::units::{Side, UnitKind};

use crate::battle::{Battle, advance_battle};
use crate::camera::pixels_per_cell;
use crate::main_menu::Screen;
use crate::outline::{DarkOutline, OutlinedMaterial};

/// Name of the material that shows the side. The models have it in blue.
const TEAM_MATERIAL: &str = "team";
/// The red of `tools/placeholders/models.py`.
const RED_TEAM: Color = Color::srgb(0.92, 0.20, 0.16);
/// Share of its colour that a team plate emits, as in `tools/models/units.py`.
const TEAM_GLOW: f32 = 0.22;

/// A full turn takes one second. The simulation does not know headings yet, so this is only for show.
const TURN_PER_STEP: f32 = TAU / 20.0;

/// Units appear at the average of their last poses. This rounds the bends of their paths, which only have eight
/// directions. On screen, units are therefore about 0.2 seconds behind the simulation.
const AVERAGED_STEPS: usize = 8;

pub struct UnitsPlugin;

impl Plugin for UnitsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_units)
            .add_observer(dress_model)
            .add_systems(
                FixedUpdate,
                follow_simulation
                    .after(advance_battle)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(Update, place_units.run_if(in_state(Screen::Battle)));
    }
}

#[derive(Component)]
pub struct DisplayedUnit {
    pub id: UnitId,
    pub side: Side,
    pub kind: UnitKind,
}

/// Position in cells, x to the east and y to the south, and heading in radians, counted anticlockwise from east.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    position: Vec2,
    heading: f32,
}

/// Smooths the movement of a unit in the simulation.
#[derive(Component)]
pub struct Motion {
    /// Poses after the last steps of the simulation, the newest at the end.
    steps: [Pose; AVERAGED_STEPS],
    /// Averages after the last two steps.
    before: Pose,
    now: Pose,
    /// Heading into which the unit is turning.
    course: f32,
}

impl Motion {
    fn at_rest(position: Vec2, heading: f32) -> Self {
        let pose = Pose { position, heading };
        Self {
            steps: [pose; AVERAGED_STEPS],
            before: pose,
            now: pose,
            course: heading,
        }
    }

    fn step_to(&mut self, position: Vec2) {
        let last = self.steps[AVERAGED_STEPS - 1];
        let way = position - last.position;
        if way != Vec2::ZERO {
            // The map counts y to the south, angles count to the north.
            self.course = (-way.y).atan2(way.x);
        }
        self.steps.rotate_left(1);
        self.steps[AVERAGED_STEPS - 1] = Pose {
            position,
            heading: turned_towards(last.heading, self.course),
        };
        self.before = self.now;
        self.now = average(&self.steps);
    }

    /// Pose between the last two steps. `fraction` runs from 0 to 1 until the next step.
    fn between(&self, fraction: f32) -> Pose {
        Pose {
            position: self.before.position.lerp(self.now.position, fraction),
            heading: self.before.heading.lerp(self.now.heading, fraction),
        }
    }
}

fn average(poses: &[Pose; AVERAGED_STEPS]) -> Pose {
    let count = AVERAGED_STEPS as f32;
    Pose {
        position: poses.iter().map(|pose| pose.position).sum::<Vec2>() / count,
        heading: poses.iter().map(|pose| pose.heading).sum::<f32>() / count,
    }
}

/// Turns by one step in the shorter direction. The result is not wrapped, so that it can be averaged.
fn turned_towards(heading: f32, course: f32) -> f32 {
    let difference = (course - heading + PI).rem_euclid(TAU) - PI;
    heading + difference.clamp(-TURN_PER_STEP, TURN_PER_STEP)
}

fn transform_of(pose: Pose) -> Transform {
    // Like the camera, units move by whole pixels. Otherwise their edges would flicker.
    let position = (pose.position * pixels_per_cell()).round() / pixels_per_cell();
    Transform::from_xyz(position.x, 0.0, position.y)
        .with_rotation(Quat::from_rotation_y(pose.heading))
}

fn in_cells(position: Position) -> Vec2 {
    Vec2::new(position.x.to_num(), position.y.to_num())
}

fn model_path(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Hamster => "models/units/hamster.glb",
        UnitKind::Wehrpflichtiger => "models/units/wehrpflichtiger.glb",
        UnitKind::Raketentrupp => "models/units/raketentrupp.glb",
        UnitKind::Spitzmaus => "models/units/spitzmaus.glb",
        UnitKind::Vielfrass => "models/units/vielfrass.glb",
    }
}

fn spawn_units(mut commands: Commands, battle: Res<Battle>, assets: Res<AssetServer>) {
    for unit in battle.units() {
        // Blue starts in the west, red in the east.
        let heading = match unit.side {
            Side::Blue => 0.0,
            Side::Red => PI,
        };
        let motion = Motion::at_rest(in_cells(unit.position), heading);
        commands.spawn((
            DisplayedUnit {
                id: unit.id,
                side: unit.side,
                kind: unit.kind,
            },
            WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model_path(unit.kind)))),
            transform_of(motion.now),
            motion,
        ));
    }
}

/// Gives a loaded model its outline and the colour of its side.
fn dress_model(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    units: Query<&DisplayedUnit>,
    children: Query<&Children>,
    surfaces: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    materials: Res<Assets<StandardMaterial>>,
    mut outlined_materials: ResMut<Assets<OutlinedMaterial>>,
) {
    let Ok(unit) = units.get(ready.entity) else {
        return;
    };
    for part in children.iter_descendants(ready.entity) {
        let Ok((name, material)) = surfaces.get(part) else {
            continue;
        };
        let Some(material) = materials.get(&material.0) else {
            continue;
        };
        let mut base = StandardMaterial {
            reflectance: 0.0,
            ..material.clone()
        };
        if name.0 == TEAM_MATERIAL && unit.side == Side::Red {
            base.base_color = RED_TEAM;
            base.emissive = RED_TEAM.to_linear() * TEAM_GLOW;
        }
        commands
            .entity(part)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(outlined_materials.add(OutlinedMaterial {
                base,
                extension: DarkOutline::default(),
            })));
    }
}

fn follow_simulation(battle: Res<Battle>, mut displayed: Query<(&DisplayedUnit, &mut Motion)>) {
    for (shown, mut motion) in &mut displayed {
        if let Some(unit) = battle.units().iter().find(|unit| unit.id == shown.id) {
            motion.step_to(in_cells(unit.position));
        }
    }
}

pub fn place_units(time: Res<Time<Fixed>>, mut units: Query<(&Motion, &mut Transform)>) {
    for (motion, mut transform) in &mut units {
        transform.set_if_neq(transform_of(motion.between(time.overstep_fraction())));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    const TOLERANCE: f32 = 1e-4;

    #[test]
    fn moves_evenly_from_one_step_to_the_next() {
        let mut motion = Motion::at_rest(Vec2::new(3.0, 5.0), 0.0);
        for step in 1..=10 {
            motion.step_to(Vec2::new(3.0 + 0.2 * step as f32, 5.0));
        }

        // The last eight steps lead from 3.6 to 5.0, those before from 3.4 to 4.8.
        for (fraction, x) in [(0.0, 4.1), (0.25, 4.15), (0.5, 4.2), (1.0, 4.3)] {
            let position = motion.between(fraction).position;
            assert!(position.distance(Vec2::new(x, 5.0)) < TOLERANCE);
        }
    }

    #[test]
    fn comes_to_rest_where_the_simulation_has_stopped() {
        let goal = Vec2::new(3.2, 5.0);
        let mut motion = Motion::at_rest(Vec2::new(3.0, 5.0), 0.0);
        for _ in 0..=AVERAGED_STEPS {
            motion.step_to(goal);
        }

        assert!(motion.now.position.distance(goal) < TOLERANCE);
        assert_eq!(motion.between(0.0), motion.between(1.0));
    }

    #[test]
    fn takes_a_bend_evenly_and_without_sliding() {
        let mut position = Vec2::ZERO;
        let mut motion = Motion::at_rest(position, 0.0);
        let mut last_turn = 0.0;
        for step in 0..40 {
            // From east to south-east, like a path from cell to cell
            let course = if step < 20 { 0.0 } else { 45_f32.to_radians() };
            position += Vec2::from_angle(course) * 0.1;
            motion.step_to(position);

            let turn = (motion.now.heading - motion.before.heading).to_degrees();
            assert!((turn - last_turn).abs() < 3.0, "step {step}: {turn}°");
            last_turn = turn;

            let way = motion.now.position - motion.before.position;
            // The map counts y to the south, angles count to the north.
            let front = Vec2::from_angle(-motion.now.heading);
            let slide = front.angle_to(way).to_degrees().abs();
            assert!(slide < 6.0, "step {step}: {slide}°");
        }
        assert!((motion.now.heading.to_degrees() + 45.0).abs() < 0.1);
    }

    #[test]
    fn model_looks_in_the_direction_of_travel() {
        for way in [
            Vec2::X,
            Vec2::NEG_X,
            Vec2::Y,
            Vec2::NEG_Y,
            Vec2::new(0.6, -0.8),
        ] {
            let mut motion = Motion::at_rest(Vec2::ZERO, 0.3);
            for step in 1..=20 {
                motion.step_to(way * step as f32);
            }
            // The front of the models points to +X.
            let front = transform_of(motion.now).rotation * Vec3::X;
            let expected = Vec3::new(way.x, 0.0, way.y);
            assert!(front.distance(expected) < TOLERANCE, "{way}: {front}");
        }
    }

    #[test]
    fn turns_in_the_shorter_direction() {
        // From 170° to -170° it is 20° across the back, more than one step of 18°.
        let heading = turned_towards(170_f32.to_radians(), -170_f32.to_radians());
        assert!((heading - 188_f32.to_radians()).abs() < TOLERANCE);
    }

    #[test]
    fn stands_on_whole_pixels() {
        let pose = Pose {
            position: Vec2::new(20.123, 18.456),
            heading: 0.0,
        };
        let position = transform_of(pose).translation;
        let pixels = position.xz() * pixels_per_cell();
        assert!(pixels.distance(pixels.round()) < 0.01, "{pixels}");
        assert!(position.xz().distance(pose.position) < 1.0 / 32.0);
    }

    #[test]
    fn every_unit_type_has_a_model_with_a_team_material() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for kind in [
            UnitKind::Hamster,
            UnitKind::Wehrpflichtiger,
            UnitKind::Raketentrupp,
            UnitKind::Spitzmaus,
            UnitKind::Vielfrass,
        ] {
            let model = fs::read(assets.join(model_path(kind))).unwrap();
            let name = format!("\"name\":\"{TEAM_MATERIAL}\"");
            assert!(
                model
                    .windows(name.len())
                    .any(|part| part == name.as_bytes()),
                "{kind:?}"
            );
        }
    }
}
