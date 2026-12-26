//! Lets destroyed vehicles explode and destroyed infantry dissolve into television static.

use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

use crate::effects::{EffectAssets, SHOT_DELAY_STEPS, show_explosion};
use crate::main_menu::Screen;
use crate::outline::OutlinedMaterial;
use crate::units::{Destroyed, Motion, follow_simulation};

/// A destroyed unit stays until the last shot has reached it. Rockets and lasers take four steps.
const REMOVAL_DELAY_STEPS: usize = SHOT_DELAY_STEPS + 4;
const DISSOLVE_SECONDS: f32 = 0.7;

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
            .add_systems(Update, dissolve.run_if(in_state(Screen::Battle)));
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sim::simulation::UnitId;
    use sim::units::{Side, UnitKind};

    use super::*;
    use crate::units::DisplayedUnit;

    /// An app with a destroyed unit, and its entity.
    fn app_with_destroyed(kind: UnitKind) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EffectAssets>()
            .init_resource::<Assets<TelevisionStatic>>()
            .add_systems(FixedUpdate, destroy_units)
            .add_systems(Update, dissolve);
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
        }
    }

    #[test]
    fn infantry_dissolves_without_an_explosion() {
        for kind in [UnitKind::Wehrpflichtiger, UnitKind::Raketentrupp] {
            let (mut app, entity) = app_with_destroyed(kind);
            assert_eq!(effects_in(&mut app), 0, "{kind:?}");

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
}
