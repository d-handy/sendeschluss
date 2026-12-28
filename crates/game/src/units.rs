//! Shows the units of the simulation and moves them smoothly between its steps.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::ecs::system::SystemParam;
use bevy::gltf::GltfMaterialName;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use sim::angle::Angle;
use sim::buildings::Building;
use sim::simulation::{Position, Target, Unit, UnitId};
use sim::units::{Side, UnitKind};

use crate::battle::{Battle, advance_battle};
use crate::camera::pixels_per_cell;
use crate::main_menu::{FLIMMER, Screen};
use crate::outline::{DarkOutline, OutlinedMaterial};

/// Name of the material that shows the side. The models have it in blue.
pub const TEAM_MATERIAL: &str = "team";
/// Name of the material of the cheeks of a Hamster. The model has them empty.
const LOAD_MATERIAL: &str = "load";
/// Share of its colour that a full cheek emits, as in `tools/placeholders/models.py`.
const LOAD_GLOW: f32 = 0.5;
/// Name of the part of a model that turns towards the target.
const TURRET_PART: &str = "turret";
/// The red of `tools/placeholders/models.py`.
const RED_TEAM: Color = Color::srgb(0.92, 0.20, 0.16);
/// Share of its colour that a team plate emits, as in `tools/models/shapes.py`.
const TEAM_GLOW: f32 = 0.22;

/// A full turn takes one second. The simulation only knows the direction of turrets, so this is only for show.
const TURN_PER_STEP: f32 = TAU / 20.0;

/// Units appear at the average of their last poses. This rounds the bends of their paths, which only have eight
/// directions. On screen, units are therefore about 0.2 seconds behind the simulation.
const AVERAGED_STEPS: usize = 8;

pub struct UnitsPlugin;

impl Plugin for UnitsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_units)
            .add_observer(dress_model)
            .add_observer(find_turret)
            .add_systems(
                FixedUpdate,
                (follow_simulation, show_loads, spawn_units)
                    .after(advance_battle)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(Update, place_units.run_if(in_state(Screen::Battle)));
    }
}

#[derive(Component, Clone, Copy)]
pub struct DisplayedUnit {
    pub id: UnitId,
    pub side: Side,
    pub kind: UnitKind,
}

/// The side whose colour the model of this unit or building shows.
#[derive(Component)]
pub struct TeamColour(pub Side);

/// Replaces [`DisplayedUnit`] once the simulation has removed the unit, so nobody can select or attack it any more.
#[derive(Component)]
pub struct Destroyed {
    pub unit: DisplayedUnit,
    /// Steps since then
    pub steps: usize,
}

/// Position in cells, x to the east and y to the south, and directions in radians, counted anticlockwise from east.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    position: Vec2,
    heading: f32,
    /// Direction of the turret on the map. The same as `heading` for units without one.
    turret: f32,
}

/// Turret of the model of this unit.
#[derive(Component)]
pub struct Turret {
    unit: Entity,
}

/// Smooths the movement of a unit in the simulation.
#[derive(Component)]
pub struct Motion {
    /// Poses after the last steps of the simulation, the newest at the end.
    steps: [Pose; AVERAGED_STEPS],
    /// Averages after the last two steps.
    before: Pose,
    now: Pose,
    /// Travel after the last two steps.
    travel_before: Travel,
    travel_now: Travel,
    /// Heading into which the unit is turning.
    course: f32,
}

/// How far and how fast a unit has moved on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Travel {
    /// In cells since the start of the match.
    pub distance: f32,
    /// In cells per step
    pub speed: f32,
}

impl Motion {
    pub fn at_rest(position: Vec2, heading: f32) -> Self {
        let pose = Pose {
            position,
            heading,
            turret: heading,
        };
        Self {
            steps: [pose; AVERAGED_STEPS],
            before: pose,
            now: pose,
            travel_before: Travel::default(),
            travel_now: Travel::default(),
            course: heading,
        }
    }

    /// `aim` is the direction in which the whole unit aims, and `turret` that of its turret.
    fn step_to(&mut self, position: Vec2, aim: Option<f32>, turret: Option<f32>) {
        let last = self.steps[AVERAGED_STEPS - 1];
        let way = position - last.position;
        if let Some(aim) = aim {
            self.course = aim;
        } else if way != Vec2::ZERO {
            self.course = direction_of(way);
        }
        let heading = turned_towards(last.heading, self.course, TURN_PER_STEP);
        self.steps.rotate_left(1);
        self.steps[AVERAGED_STEPS - 1] = Pose {
            position,
            heading,
            // The simulation already limits the speed of turrets.
            turret: turret.map_or(heading, |turret| turned_towards(last.turret, turret, PI)),
        };
        self.finish_step();
    }

    /// Lets the unit come to rest at its last pose.
    pub fn hold(&mut self) {
        self.steps.rotate_left(1);
        self.steps[AVERAGED_STEPS - 1] = self.steps[AVERAGED_STEPS - 2];
        self.finish_step();
    }

    fn finish_step(&mut self) {
        self.before = self.now;
        self.now = average(&self.steps);
        let speed = self.before.position.distance(self.now.position);
        self.travel_before = self.travel_now;
        self.travel_now = Travel {
            distance: self.travel_before.distance + speed,
            speed,
        };
    }

    /// Travel between the last two steps. `fraction` as in [`Motion::between`].
    pub fn travel(&self, fraction: f32) -> Travel {
        let (before, now) = (self.travel_before, self.travel_now);
        Travel {
            distance: before.distance.lerp(now.distance, fraction),
            speed: before.speed.lerp(now.speed, fraction),
        }
    }

    /// Pose between the last two steps. `fraction` runs from 0 to 1 until the next step.
    fn between(&self, fraction: f32) -> Pose {
        Pose {
            position: self.before.position.lerp(self.now.position, fraction),
            heading: self.before.heading.lerp(self.now.heading, fraction),
            turret: self.before.turret.lerp(self.now.turret, fraction),
        }
    }

    /// Point at which shots leave the weapon. `fraction` as in [`Motion::between`].
    pub fn muzzle(&self, kind: UnitKind, fraction: f32) -> Vec3 {
        let pose = self.between(fraction);
        // Measured in the models, which look to +X.
        let on_hull = match kind {
            UnitKind::Hamster => Vec3::ZERO,
            UnitKind::Wehrpflichtiger => Vec3::new(0.46, 0.46, -0.14),
            UnitKind::Raketentrupp => Vec3::new(0.63, 0.66, -0.21),
            UnitKind::Spitzmaus => Vec3::new(0.36, 0.78, 0.0),
            UnitKind::Vielfrass => {
                let pivot = Vec3::new(-0.08, 0.56, 0.0);
                pivot + turret_rotation(pose) * Vec3::new(1.42, 0.10, 0.0)
            }
        };
        transform_of(pose).transform_point(on_hull)
    }

    /// Place of the unit on the ground. `fraction` as in [`Motion::between`].
    pub fn foot(&self, fraction: f32) -> Vec3 {
        transform_of(self.between(fraction)).translation
    }

    /// Point at which shots hit the unit. `fraction` as in [`Motion::between`].
    pub fn centre(&self, fraction: f32) -> Vec3 {
        self.foot(fraction) + 0.4 * Vec3::Y
    }
}

fn average(poses: &[Pose; AVERAGED_STEPS]) -> Pose {
    let count = AVERAGED_STEPS as f32;
    Pose {
        position: poses.iter().map(|pose| pose.position).sum::<Vec2>() / count,
        heading: poses.iter().map(|pose| pose.heading).sum::<f32>() / count,
        turret: poses.iter().map(|pose| pose.turret).sum::<f32>() / count,
    }
}

/// Turns in the shorter direction. The result is not wrapped, so that it can be averaged.
fn turned_towards(heading: f32, course: f32, largest_turn: f32) -> f32 {
    let difference = (course - heading + PI).rem_euclid(TAU) - PI;
    heading + difference.clamp(-largest_turn, largest_turn)
}

fn direction_of(way: Vec2) -> f32 {
    // The map counts y to the south, angles count to the north.
    (-way.y).atan2(way.x)
}

fn in_radians(angle: Angle) -> f32 {
    // The simulation counts clockwise.
    -f32::from(angle.0) / 65536.0 * TAU
}

/// Direction of the target if the whole unit has to turn towards it.
fn aim_of(unit: &Unit, units: &[Unit], buildings: &[Building]) -> Option<f32> {
    if unit.turret.is_some() || unit.is_moving() {
        return None;
    }
    let place = match unit.target? {
        Target::Unit(id) => units.iter().find(|other| other.id == id)?.position,
        Target::Building(id) => {
            let building = buildings.iter().find(|building| building.id == id)?;
            building.closest_point(unit.position)
        }
    };
    Some(direction_of(in_cells(place) - in_cells(unit.position)))
}

fn transform_of(pose: Pose) -> Transform {
    // Like the camera, units move by whole pixels. Otherwise their edges would flicker.
    let position = (pose.position * pixels_per_cell()).round() / pixels_per_cell();
    Transform::from_xyz(position.x, 0.0, position.y)
        .with_rotation(Quat::from_rotation_y(pose.heading))
}

/// Rotation of the turret on its hull.
fn turret_rotation(pose: Pose) -> Quat {
    Quat::from_rotation_y(pose.turret - pose.heading)
}

fn in_cells(position: Position) -> Vec2 {
    Vec2::new(position.x.to_num(), position.y.to_num())
}

pub fn model_path(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Hamster => "models/units/hamster.glb",
        UnitKind::Wehrpflichtiger => "models/units/wehrpflichtiger.glb",
        UnitKind::Raketentrupp => "models/units/raketentrupp.glb",
        UnitKind::Spitzmaus => "models/units/spitzmaus.glb",
        UnitKind::Vielfrass => "models/units/vielfrass.glb",
    }
}

/// Shows the units of the map and those that have appeared since the last step.
fn spawn_units(
    mut commands: Commands,
    battle: Res<Battle>,
    assets: Res<AssetServer>,
    displayed: Query<&DisplayedUnit>,
) {
    for unit in battle.units() {
        if displayed.iter().any(|shown| shown.id == unit.id) {
            continue;
        }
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
            TeamColour(unit.side),
            WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model_path(unit.kind)))),
            transform_of(motion.now),
            motion,
        ));
    }
}

/// How a surface differs from its model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Finish {
    Unchanged,
    RedTeam,
    /// Cheeks of a Hamster with Flimmer on board.
    Loaded,
}

/// The material in the model and its finish.
type MaterialKey = (AssetId<StandardMaterial>, Finish);

/// Outlined materials of the units and buildings. Equal parts share one, because Bevy draws them together only then.
#[derive(SystemParam)]
struct ModelMaterials<'w, 's> {
    originals: Res<'w, Assets<StandardMaterial>>,
    outlined: ResMut<'w, Assets<OutlinedMaterial>>,
    shared: Local<'s, HashMap<MaterialKey, Handle<OutlinedMaterial>>>,
}

impl ModelMaterials<'_, '_> {
    /// Returns `None` if the material of the model is not loaded.
    fn outlined(
        &mut self,
        original: &Handle<StandardMaterial>,
        finish: Finish,
    ) -> Option<Handle<OutlinedMaterial>> {
        let key = (original.id(), finish);
        if let Some(material) = self.shared.get(&key) {
            return Some(material.clone());
        }
        let mut base = StandardMaterial {
            reflectance: 0.0,
            ..self.originals.get(original)?.clone()
        };
        let new_colour = match finish {
            Finish::Unchanged => None,
            Finish::RedTeam => Some((RED_TEAM, TEAM_GLOW)),
            Finish::Loaded => Some((FLIMMER, LOAD_GLOW)),
        };
        if let Some((colour, glow)) = new_colour {
            base.base_color = colour;
            base.emissive = colour.to_linear() * glow;
        }
        let material = self.outlined.add(OutlinedMaterial {
            base,
            extension: DarkOutline::default(),
        });
        self.shared.insert(key, material.clone());
        Some(material)
    }
}

/// Surface that shows whether a Hamster has Flimmer on board.
#[derive(Component)]
struct Cheek {
    unit: Entity,
    empty: Handle<OutlinedMaterial>,
    loaded: Handle<OutlinedMaterial>,
}

/// Gives a loaded model its outline and the colour of its side.
fn dress_model(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    teams: Query<&TeamColour>,
    children: Query<&Children>,
    surfaces: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ModelMaterials,
) {
    let Ok(team) = teams.get(ready.entity) else {
        return;
    };
    for part in children.iter_descendants(ready.entity) {
        let Ok((name, original)) = surfaces.get(part) else {
            continue;
        };
        let finish = if name.0 == TEAM_MATERIAL && team.0 == Side::Red {
            Finish::RedTeam
        } else {
            Finish::Unchanged
        };
        let Some(material) = materials.outlined(&original.0, finish) else {
            continue;
        };
        if name.0 == LOAD_MATERIAL
            && let Some(loaded) = materials.outlined(&original.0, Finish::Loaded)
        {
            commands.entity(part).insert(Cheek {
                unit: ready.entity,
                empty: material.clone(),
                loaded,
            });
        }
        commands
            .entity(part)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(material));
    }
}

fn show_loads(
    battle: Res<Battle>,
    displayed: Query<&DisplayedUnit>,
    mut cheeks: Query<(&Cheek, &mut MeshMaterial3d<OutlinedMaterial>)>,
) {
    for (cheek, mut material) in &mut cheeks {
        // The cheeks of a destroyed Hamster stay as they are.
        let Ok(shown) = displayed.get(cheek.unit) else {
            continue;
        };
        let mut loaded = battle.units().iter().filter(|unit| unit.load > 0);
        let wanted = if loaded.any(|unit| unit.id == shown.id) {
            &cheek.loaded
        } else {
            &cheek.empty
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
}

/// Marks the turret of a loaded model.
fn find_turret(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    for part in children.iter_descendants(ready.entity) {
        if names
            .get(part)
            .is_ok_and(|name| name.as_str() == TURRET_PART)
        {
            commands.entity(part).insert(Turret { unit: ready.entity });
        }
    }
}

/// Moves the units and marks the destroyed ones.
pub fn follow_simulation(
    mut commands: Commands,
    battle: Res<Battle>,
    mut displayed: Query<(Entity, &DisplayedUnit, &mut Motion)>,
) {
    let units = battle.units();
    for (entity, shown, mut motion) in &mut displayed {
        if let Some(unit) = units.iter().find(|unit| unit.id == shown.id) {
            motion.step_to(
                in_cells(unit.position),
                aim_of(unit, units, battle.buildings()),
                unit.turret.map(in_radians),
            );
        } else {
            commands
                .entity(entity)
                .remove::<DisplayedUnit>()
                .insert(Destroyed {
                    unit: *shown,
                    steps: 0,
                });
        }
    }
}

pub fn place_units(
    time: Res<Time<Fixed>>,
    mut units: Query<(&Motion, &mut Transform), Without<Turret>>,
    mut turrets: Query<(&Turret, &mut Transform)>,
) {
    let fraction = time.overstep_fraction();
    for (motion, mut transform) in &mut units {
        transform.set_if_neq(transform_of(motion.between(fraction)));
    }
    for (turret, mut transform) in &mut turrets {
        if let Ok((motion, _)) = units.get(turret.unit) {
            let turned = transform.with_rotation(turret_rotation(motion.between(fraction)));
            transform.set_if_neq(turned);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use bevy::ecs::system::RunSystemOnce;
    use sim::map::Map;

    use super::*;
    use crate::battle::{BattlePlugin, advance_battle, rules_of_the_game};

    const TOLERANCE: f32 = 1e-4;

    #[test]
    fn moves_evenly_from_one_step_to_the_next() {
        let mut motion = Motion::at_rest(Vec2::new(3.0, 5.0), 0.0);
        for step in 1..=10 {
            motion.step_to(Vec2::new(3.0 + 0.2 * step as f32, 5.0), None, None);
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
            motion.step_to(goal, None, None);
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
            motion.step_to(position, None, None);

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
                motion.step_to(way * step as f32, None, None);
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
        let heading = turned_towards(170_f32.to_radians(), -170_f32.to_radians(), TURN_PER_STEP);
        assert!((heading - 188_f32.to_radians()).abs() < TOLERANCE);
    }

    #[test]
    fn standing_unit_turns_towards_its_target() {
        let place = Vec2::new(3.0, 5.0);
        let mut motion = Motion::at_rest(place, 0.0);
        let aim = direction_of(Vec2::new(0.0, 4.0));
        for _ in 0..20 {
            motion.step_to(place, Some(aim), None);
        }
        // To the south
        let front = transform_of(motion.now).rotation * Vec3::X;
        assert!(front.distance(Vec3::Z) < TOLERANCE, "{front}");
    }

    #[test]
    fn unit_without_a_turret_aims_at_the_building_under_fire() {
        let row = format!("{:?},", ".".repeat(12)).repeat(12);
        let map = Map::from_ron(&format!(
            "(
                terrain: [{row}],
                units: [(side: Blue, unit: Spitzmaus, cell: (4, 3))],
                buildings: [(side: Red, building: Reaktor, cell: (3, 7))],
            )"
        ));
        let (map, rules) = (map.unwrap(), rules_of_the_game());
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules });
        let world = app.world_mut();
        for _ in 0..5 {
            world.run_system_once(advance_battle).unwrap();
        }
        let battle = world.resource::<Battle>();
        let aim = aim_of(&battle.units()[0], battle.units(), battle.buildings());
        // To the south
        let aim = aim.expect("the building is in range");
        assert!((aim + PI / 2.0).abs() < TOLERANCE, "{aim}");
    }

    #[test]
    fn turret_keeps_its_direction_while_the_hull_turns() {
        let mut motion = Motion::at_rest(Vec2::ZERO, 0.0);
        // The turret points to the south, and the unit drives to the west.
        let turret = in_radians(Angle(0x4000));
        for step in 1..=30 {
            motion.step_to(Vec2::NEG_X * step as f32, None, Some(turret));
        }
        let hull = transform_of(motion.now).rotation;
        assert!((hull * Vec3::X).distance(Vec3::NEG_X) < TOLERANCE);
        let barrel = hull * turret_rotation(motion.now) * Vec3::X;
        assert!(barrel.distance(Vec3::Z) < TOLERANCE, "{barrel}");
    }

    #[test]
    fn muzzle_follows_the_hull_or_the_turret() {
        let mut motion = Motion::at_rest(Vec2::new(4.0, 6.0), 0.0);
        let south = in_radians(Angle(0x4000));
        for _ in 0..20 {
            motion.step_to(Vec2::new(4.0, 6.0), None, Some(south));
        }
        // The hull still looks to the east.
        for (kind, expected) in [
            (UnitKind::Spitzmaus, Vec3::new(4.36, 0.78, 6.0)),
            (UnitKind::Vielfrass, Vec3::new(3.92, 0.66, 7.42)),
        ] {
            let muzzle = motion.muzzle(kind, 1.0);
            // Units stand on whole pixels.
            assert!(muzzle.distance(expected) < 0.03, "{kind:?}: {muzzle}");
        }
    }

    #[test]
    fn spawns_only_units_that_are_not_displayed_yet() {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<WorldAsset>()
            .add_plugins(BattlePlugin { map, rules })
            .add_systems(Update, spawn_units);
        let world = app.world_mut();
        // The others are missing, as if they had just left their building.
        world.spawn(DisplayedUnit {
            id: UnitId(0),
            side: Side::Blue,
            kind: UnitKind::Hamster,
        });
        for _ in 0..2 {
            world.run_schedule(Update);
        }

        let mut displayed = world.query::<&DisplayedUnit>();
        let mut shown: Vec<_> = displayed.iter(world).map(|unit| unit.id.0).collect();
        shown.sort_unstable();
        let count = world.resource::<Battle>().units().len() as u32;
        assert_eq!(shown, (0..count).collect::<Vec<_>>());
    }

    #[test]
    fn marks_units_that_the_simulation_no_longer_has() {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .add_systems(Update, follow_simulation);
        let world = app.world_mut();
        let [living, destroyed] = [0, 99].map(|id| {
            let unit = DisplayedUnit {
                id: UnitId(id),
                side: Side::Blue,
                kind: UnitKind::Hamster,
            };
            world.spawn((unit, Motion::at_rest(Vec2::ZERO, 0.0))).id()
        });
        world.run_schedule(Update);

        for (entity, is_destroyed) in [(living, false), (destroyed, true)] {
            let entity = world.entity(entity);
            assert_eq!(entity.contains::<Destroyed>(), is_destroyed);
            assert_eq!(entity.contains::<DisplayedUnit>(), !is_destroyed);
        }
    }

    #[test]
    fn equal_parts_share_a_material_and_the_red_side_has_its_own() {
        let mut world = World::new();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<Assets<OutlinedMaterial>>();
        let mut originals = world.resource_mut::<Assets<StandardMaterial>>();
        let olive = originals.add(Color::srgb(0.4, 0.5, 0.3));
        let team = originals.add(Color::srgb(0.1, 0.3, 0.9));

        let check = move |mut materials: ModelMaterials| {
            let first = materials.outlined(&olive, Finish::Unchanged).unwrap();
            let second = materials.outlined(&olive, Finish::Unchanged).unwrap();
            assert_eq!(first, second);
            let blue = materials.outlined(&team, Finish::Unchanged).unwrap();
            let red = materials.outlined(&team, Finish::RedTeam).unwrap();
            let second_red = materials.outlined(&team, Finish::RedTeam).unwrap();
            assert_eq!(red, second_red);

            assert_eq!(materials.outlined.len(), 3);
            for (material, colour) in [
                (first, Color::srgb(0.4, 0.5, 0.3)),
                (blue, Color::srgb(0.1, 0.3, 0.9)),
                (red, RED_TEAM),
            ] {
                let material = materials.outlined.get(&material).unwrap();
                assert_eq!(material.base.base_color, colour);
            }
        };
        world.run_system_once(check).unwrap();
    }

    #[test]
    fn cheeks_show_whether_a_hamster_has_a_load() {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<Assets<OutlinedMaterial>>();
        let world = app.world_mut();
        let mut materials = world.resource_mut::<Assets<OutlinedMaterial>>();
        let [empty, loaded] = [0, 1].map(|_| materials.add(OutlinedMaterial::default()));
        let hamster = UnitId(0);
        let unit = world.spawn(DisplayedUnit {
            id: hamster,
            side: Side::Blue,
            kind: UnitKind::Hamster,
        });
        let unit = unit.id();
        let cheek = Cheek {
            unit,
            empty: empty.clone(),
            loaded: loaded.clone(),
        };
        let cheek = world.spawn((cheek, MeshMaterial3d(empty.clone()))).id();
        let shown = |world: &mut World| {
            world.run_system_once(show_loads).unwrap();
            let material = world.get::<MeshMaterial3d<OutlinedMaterial>>(cheek);
            material.unwrap().0.clone()
        };
        assert_eq!(shown(world), empty);

        // The Hamster drives to the field without an order.
        let has_load = |world: &World| {
            let mut units = world.resource::<Battle>().units().iter();
            units.any(|unit| unit.id == hamster && unit.load > 0)
        };
        for _ in 0..600 {
            if has_load(world) {
                break;
            }
            world.run_system_once(advance_battle).unwrap();
        }
        assert!(has_load(world));
        assert_eq!(shown(world), loaded);
    }

    #[test]
    fn model_of_the_hamster_has_cheeks() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let model = fs::read(assets.join(model_path(UnitKind::Hamster))).unwrap();
        let name = format!("\"name\":\"{LOAD_MATERIAL}\"");
        assert!(
            model
                .windows(name.len())
                .any(|part| part == name.as_bytes())
        );
    }

    #[test]
    fn travel_adds_up_the_way_and_ends_with_the_movement() {
        let mut motion = Motion::at_rest(Vec2::ZERO, 0.0);
        for x in 1..=20 {
            motion.step_to(Vec2::new(0.1 * x as f32, 0.0), None, None);
        }
        let travel = motion.travel(1.0);
        assert!((travel.speed - 0.1).abs() < TOLERANCE, "{travel:?}");

        for _ in 0..=AVERAGED_STEPS {
            motion.hold();
        }
        let travel = motion.travel(0.0);
        assert!((travel.distance - 2.0).abs() < TOLERANCE, "{travel:?}");
        assert!(travel.speed.abs() < TOLERANCE, "{travel:?}");
    }

    #[test]
    fn destroyed_unit_comes_to_rest_and_keeps_its_turret() {
        let mut motion = Motion::at_rest(Vec2::ZERO, 0.0);
        let goal = Vec2::new(0.5, 0.0);
        motion.step_to(goal, None, Some(1.0));
        for _ in 0..AVERAGED_STEPS {
            motion.hold();
        }
        let pose = motion.between(0.0);
        assert!(pose.position.distance(goal) < TOLERANCE, "{pose:?}");
        assert!((pose.turret - 1.0).abs() < TOLERANCE, "{pose:?}");
    }

    #[test]
    fn stands_on_whole_pixels() {
        let pose = Pose {
            position: Vec2::new(20.123, 18.456),
            heading: 0.0,
            turret: 0.0,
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
    #[test]
    fn model_of_the_tank_has_a_turret() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let model = fs::read(assets.join(model_path(UnitKind::Vielfrass))).unwrap();
        let name = format!("\"name\":\"{TURRET_PART}\"");
        assert!(
            model
                .windows(name.len())
                .any(|part| part == name.as_bytes())
        );
    }
}
