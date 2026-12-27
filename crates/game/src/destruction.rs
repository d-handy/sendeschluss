//! Lets destroyed vehicles explode, infantry dissolve into television static and buildings sink into the ground.

use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use sim::simulation::STEPS_PER_SECOND;

use crate::buildings::{Collapsing, DisplayedBuilding};
use crate::effects::{EffectAssets, SHOT_DELAY_STEPS, show_explosion};
use crate::main_menu::Screen;
use crate::outline::OutlinedMaterial;
use crate::sounds::{PlaySound, Sound};
use crate::units::{Destroyed, Motion, follow_simulation};

/// A destroyed unit stays until the last shot has reached it. Rockets and lasers take four steps.
const REMOVAL_DELAY_STEPS: usize = SHOT_DELAY_STEPS + 4;
const DISSOLVE_SECONDS: f32 = 0.7;

/// Buildings wait as long as units.
const COLLAPSE_DELAY: f32 = REMOVAL_DELAY_STEPS as f32 / STEPS_PER_SECOND as f32;
const COLLAPSE_SECONDS: f32 = 1.0;
/// Deeper than the highest building, in cells.
const SINK_DEPTH: f32 = 4.0;
const EXPLOSIONS: u32 = 6;
const EXPLOSION_INTERVAL: f32 = 0.14;
/// Height of the explosions in cells. Lower ones would be hidden inside the building.
const EXPLOSION_HEIGHT: f32 = 1.5;

pub struct DestructionPlugin;

impl Plugin for DestructionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<TelevisionStatic>::default())
            .add_systems(
                FixedUpdate,
                destroy_units
                    .after(follow_simulation)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(
                Update,
                (dissolve, collapse).run_if(in_state(Screen::Battle)),
            );
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct TelevisionStatic {
    /// Place of the unit on the ground in cells.
    #[uniform(0)]
    origin: Vec3,
    /// From 0 to 1
    #[uniform(0)]
    progress: f32,
}

impl Material for TelevisionStatic {
    fn fragment_shader() -> ShaderRef {
        "shaders/static.wesl".into()
    }

    /// Opaque objects write their depth before the shader leaves out pixels, which would hide the ground behind.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
struct Dissolving {
    material: Handle<TelevisionStatic>,
    /// In seconds
    age: f32,
}

fn destroy_units(
    mut commands: Commands,
    effects: Res<EffectAssets>,
    mut materials: ResMut<Assets<TelevisionStatic>>,
    mut units: Query<(Entity, &mut Destroyed, &mut Motion)>,
    children: Query<&Children>,
    surfaces: Query<(), With<MeshMaterial3d<OutlinedMaterial>>>,
) {
    for (entity, mut destroyed, mut motion) in &mut units {
        motion.hold();
        if destroyed.steps < REMOVAL_DELAY_STEPS {
            destroyed.steps += 1;
            continue;
        }
        if destroyed.unit.kind.is_vehicle() {
            show_explosion(&mut commands, &effects, motion.centre(1.0));
            commands.entity(entity).despawn();
            continue;
        }

        commands.trigger(PlaySound::at(Sound::Static, motion.foot(1.0)));
        let material = materials.add(TelevisionStatic {
            origin: motion.foot(1.0),
            progress: 0.0,
        });
        for part in children.iter_descendants(entity) {
            if surfaces.contains(part) {
                commands
                    .entity(part)
                    .remove::<MeshMaterial3d<OutlinedMaterial>>()
                    .insert(MeshMaterial3d(material.clone()));
            }
        }
        commands
            .entity(entity)
            .remove::<(Destroyed, Motion)>()
            .insert(Dissolving { material, age: 0.0 });
    }
}

fn dissolve(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<TelevisionStatic>>,
    mut units: Query<(Entity, &mut Dissolving)>,
) {
    for (entity, mut unit) in &mut units {
        unit.age += time.delta_secs();
        if unit.age >= DISSOLVE_SECONDS {
            commands.entity(entity).despawn();
        } else if let Some(mut material) = materials.get_mut(&unit.material) {
            material.progress = unit.age / DISSOLVE_SECONDS;
        }
    }
}

/// Lets destroyed buildings sink while explosions spread over them.
fn collapse(
    mut commands: Commands,
    time: Res<Time>,
    effects: Res<EffectAssets>,
    mut buildings: Query<(Entity, &DisplayedBuilding, &mut Collapsing, &mut Transform)>,
) {
    for (entity, building, mut collapsing, mut transform) in &mut buildings {
        collapsing.seconds += time.delta_secs();
        let age = collapsing.seconds - COLLAPSE_DELAY;
        while collapsing.explosions < EXPLOSIONS
            && collapsing.explosions as f32 * EXPLOSION_INTERVAL <= age
        {
            let place = explosion_place(building.footprint(), collapsing.explosions);
            if collapsing.explosions == 0 {
                commands.trigger(PlaySound::at(Sound::Collapse, place));
            }
            show_explosion(&mut commands, &effects, place);
            collapsing.explosions += 1;
        }
        let share = age / COLLAPSE_SECONDS;
        if share >= 1.0 {
            commands.entity(entity).despawn();
        } else if share > 0.0 {
            // Falls faster and faster.
            transform.translation.y = -SINK_DEPTH * share * share;
        }
    }
}

fn explosion_place(footprint: Rect, number: u32) -> Vec3 {
    // Multiples of these numbers spread evenly without a visible pattern.
    let share = (Vec2::new(0.755, 0.570) * (number + 1) as f32).fract();
    let place = footprint.min + share * footprint.size();
    Vec3::new(place.x, EXPLOSION_HEIGHT, place.y)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sim::buildings::BuildingKind;
    use sim::simulation::UnitId;
    use sim::units::{Side, UnitKind};

    use super::*;
    use crate::buildings::building_at;
    use crate::sounds::recording::{record_sounds, take_sounds};
    use crate::units::DisplayedUnit;

    /// An app with a destroyed unit, and its entity.
    fn app_with_destroyed(kind: UnitKind) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EffectAssets>()
            .init_resource::<Assets<TelevisionStatic>>()
            .add_systems(FixedUpdate, destroy_units)
            .add_systems(Update, dissolve);
        record_sounds(&mut app);
        let unit = DisplayedUnit {
            id: UnitId(0),
            side: Side::Red,
            kind,
        };
        let motion = Motion::at_rest(Vec2::new(3.0, 4.0), 0.0);
        let entity = app
            .world_mut()
            .spawn((Destroyed { unit, steps: 0 }, motion))
            .id();
        for _ in 0..REMOVAL_DELAY_STEPS {
            app.world_mut().run_schedule(FixedUpdate);
        }
        assert!(app.world().entity(entity).contains::<Motion>());
        assert_eq!(effects_in(&mut app), 0);

        app.world_mut().run_schedule(FixedUpdate);
        (app, entity)
    }

    fn effects_in(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&Mesh3d>().iter(world).count()
    }

    #[test]
    fn vehicles_explode_when_the_last_shot_has_arrived() {
        for kind in [UnitKind::Hamster, UnitKind::Spitzmaus, UnitKind::Vielfrass] {
            let (mut app, entity) = app_with_destroyed(kind);
            assert!(app.world().get_entity(entity).is_err(), "{kind:?}");
            assert!(effects_in(&mut app) > 0, "{kind:?}");
            assert_eq!(take_sounds(app.world_mut()), [Sound::Explosion]);
        }
    }

    #[test]
    fn infantry_dissolves_without_an_explosion() {
        for kind in [UnitKind::Wehrpflichtiger, UnitKind::Raketentrupp] {
            let (mut app, entity) = app_with_destroyed(kind);
            assert_eq!(effects_in(&mut app), 0, "{kind:?}");
            assert_eq!(take_sounds(app.world_mut()), [Sound::Static]);

            let mut wait = |seconds| {
                let world = app.world_mut();
                let mut time = world.resource_mut::<Time>();
                time.advance_by(Duration::from_secs_f32(seconds));
                world.run_schedule(Update);
                world.get_entity(entity).is_ok()
            };
            assert!(wait(0.5 * DISSOLVE_SECONDS), "{kind:?}");
            assert!(!wait(0.6 * DISSOLVE_SECONDS), "{kind:?}");
        }
    }

    #[test]
    fn building_sinks_under_explosions_when_the_last_shot_has_arrived() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EffectAssets>()
            .add_systems(Update, collapse);
        record_sounds(&mut app);
        let building = building_at(0, Side::Red, BuildingKind::Kaserne, (3, 4));
        let entity = app
            .world_mut()
            .spawn((building, Collapsing::default(), Transform::default()))
            .id();
        let height_after = |app: &mut App, seconds| {
            let world = app.world_mut();
            let mut time = world.resource_mut::<Time>();
            time.advance_by(Duration::from_secs_f32(seconds));
            world.run_schedule(Update);
            let building = world.get::<Transform>(entity);
            building.map(|transform| transform.translation.y)
        };

        assert_eq!(height_after(&mut app, 0.9 * COLLAPSE_DELAY), Some(0.0));
        assert_eq!(effects_in(&mut app), 0);

        let half = height_after(&mut app, 0.1 * COLLAPSE_DELAY + 0.5 * COLLAPSE_SECONDS);
        assert!(half.is_some_and(|height| height < 0.0), "{half:?}");
        let explosions = effects_in(&mut app);
        assert!(explosions > 0);

        assert_eq!(height_after(&mut app, 0.6 * COLLAPSE_SECONDS), None);
        assert!(effects_in(&mut app) > explosions);
        let sounds = take_sounds(app.world_mut());
        let count = |wanted| sounds.iter().filter(|sound| **sound == wanted).count();
        assert_eq!(count(Sound::Collapse), 1);
        assert_eq!(count(Sound::Explosion), EXPLOSIONS as usize);
    }

    #[test]
    fn explosions_stay_above_the_building() {
        let footprint = Rect::new(3.0, 4.0, 8.0, 6.0);
        for number in 0..EXPLOSIONS {
            let place = explosion_place(footprint, number);
            assert!(footprint.contains(place.xz()), "{place}");
        }
    }
}
