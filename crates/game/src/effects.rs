//! Tracers, rockets, laser beams and explosions. They only show what the simulation has already decided.

use std::collections::VecDeque;
use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::simulation::{Shot, Target};
use sim::units::{UnitKind, WeaponKind};

use crate::battle::Battle;
use crate::buildings::DisplayedBuilding;
use crate::main_menu::Screen;
use crate::sounds::{PlaySound, Sound};
use crate::units::{Destroyed, DisplayedUnit, Motion, follow_simulation, place_units};

/// Shots wait for the units, which appear a little behind the simulation. Otherwise a laser would fire before its
/// turret points at the target.
pub const SHOT_DELAY_STEPS: usize = 4;

/// Cells per second
const BULLET_SPEED: f32 = 30.0;
/// Time between the two tracers that show one shot of a machine gun, in seconds.
const TRACER_INTERVAL: f32 = 0.08;
const ROCKET_SECONDS: f32 = 0.2;
const BEAM_SECONDS: f32 = 0.2;
/// Thickness of a laser beam in cells when it appears and before it disappears.
const BEAM_THICKNESS: (f32, f32) = (0.10, 0.03);
/// Distance between the puffs of smoke behind a rocket in cells.
const PUFF_DISTANCE: f32 = 0.3;

pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShotQueue>()
            .add_systems(Startup, create_assets)
            .add_systems(
                FixedUpdate,
                show_shots
                    .after(follow_simulation)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(
                Update,
                (move_projectiles, move_beams, move_particles)
                    .chain()
                    .after(place_units)
                    .run_if(in_state(Screen::Battle)),
            );
    }
}

/// The shots of the last steps, the oldest at the front.
#[derive(Resource, Default)]
struct ShotQueue(VecDeque<Vec<Shot>>);

impl ShotQueue {
    /// Adds the shots of a step and returns those that are due now.
    fn delay(&mut self, shots: &[Shot]) -> Vec<Shot> {
        self.0.push_back(shots.to_vec());
        if self.0.len() > SHOT_DELAY_STEPS {
            self.0.pop_front().unwrap_or_default()
        } else {
            Vec::new()
        }
    }
}

#[derive(Clone, Copy)]
enum Paint {
    Flash,
    PaleTracer,
    AmberTracer,
    Rocket,
    Smoke,
    Laser,
    Fireball,
    Embers,
    Debris,
    DarkSmoke,
}

impl Paint {
    /// In the order of their numbers.
    const ALL: [Self; 10] = [
        Self::Flash,
        Self::PaleTracer,
        Self::AmberTracer,
        Self::Rocket,
        Self::Smoke,
        Self::Laser,
        Self::Fireball,
        Self::Embers,
        Self::Debris,
        Self::DarkSmoke,
    ];

    fn material(self) -> StandardMaterial {
        let flat = |red, green, blue| StandardMaterial {
            base_color: Color::srgb_u8(red, green, blue),
            unlit: true,
            ..default()
        };
        // Values above 1 glow.
        let glowing = |red, green, blue| StandardMaterial {
            base_color: Color::BLACK,
            emissive: LinearRgba::rgb(red, green, blue),
            ..default()
        };
        match self {
            Self::Flash => flat(0xFF, 0xF0, 0xC8),
            Self::PaleTracer => flat(0xFF, 0xD0, 0x80),
            Self::AmberTracer => flat(0xFF, 0xB6, 0x27),
            Self::Rocket => flat(0xE6, 0xEC, 0xF3),
            Self::Smoke => flat(0x5C, 0x56, 0x58),
            // Brighter than white in all channels, so the beam is white and its glow cyan.
            Self::Laser => glowing(1.2, 7.0, 9.0),
            Self::Fireball => glowing(4.0, 1.6, 0.25),
            Self::Embers => glowing(2.0, 0.30, 0.05),
            Self::Debris => flat(0x24, 0x26, 0x2B),
            Self::DarkSmoke => flat(0x35, 0x31, 0x35),
        }
    }
}

/// All effects share one mesh, which their transforms stretch, and a few materials.
#[derive(Resource, Clone, Default)]
pub struct EffectAssets {
    cube: Handle<Mesh>,
    paints: [Handle<StandardMaterial>; Paint::ALL.len()],
}

impl EffectAssets {
    /// The effect is invisible until its system has placed it.
    fn body(&self, paint: Paint) -> impl Bundle + use<> {
        (
            Mesh3d(self.cube.clone()),
            MeshMaterial3d(self.paints[paint as usize].clone()),
            NotShadowCaster,
            Transform::from_scale(Vec3::ZERO),
        )
    }
}

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(EffectAssets {
        cube: meshes.add(Cuboid::from_size(Vec3::ONE)),
        paints: Paint::ALL.map(|paint| materials.add(paint.material())),
    });
}

/// Flies to its target and follows it if it is a unit.
#[derive(Component)]
struct Projectile {
    from: Vec3,
    to: Vec3,
    target: Entity,
    /// In seconds. Negative until the projectile leaves the barrel.
    age: f32,
    /// Duration of the flight.
    seconds: f32,
    /// Length and thickness in cells.
    size: Vec2,
    is_rocket: bool,
    /// Number of puffs that a rocket has left behind.
    puffs: u32,
}

/// Connects the barrel and the target as long as it lasts.
#[derive(Component)]
struct Beam {
    shooter: Entity,
    kind: UnitKind,
    target: Entity,
    from: Vec3,
    to: Vec3,
    age: f32,
}

/// Small cube that changes its size: a flash, a spark, a piece of debris or a puff of smoke.
#[derive(Component, Clone, Copy)]
struct Particle {
    from: Vec3,
    /// In cells per second
    velocity: Vec3,
    /// In cells per second squared
    gravity: f32,
    /// In seconds. Negative until the particle appears.
    age: f32,
    seconds: f32,
    /// Side in cells at the beginning and at the end.
    size: (f32, f32),
}

impl Particle {
    fn flash(place: Vec3, size: f32, delay: f32) -> Self {
        Self {
            from: place,
            velocity: Vec3::ZERO,
            gravity: 0.0,
            age: -delay,
            seconds: 0.07,
            size: (size, 0.5 * size),
        }
    }

    fn smoke(place: Vec3) -> Self {
        Self {
            from: place,
            velocity: 0.5 * Vec3::Y,
            gravity: 0.0,
            age: 0.0,
            seconds: 0.5,
            size: (0.16, 0.0),
        }
    }
}

fn show_shots(
    mut commands: Commands,
    battle: Res<Battle>,
    assets: Res<EffectAssets>,
    mut queue: ResMut<ShotQueue>,
    displayed: Query<(Entity, &DisplayedUnit, &Motion)>,
    destroyed: Query<(Entity, &Destroyed, &Motion)>,
    buildings: Query<(Entity, &DisplayedBuilding)>,
) {
    for shot in queue.delay(battle.shots()) {
        let find = |id| {
            // Units that the shots of this step have destroyed are still visible.
            let destroyed = destroyed
                .iter()
                .map(|(entity, destroyed, motion)| (entity, &destroyed.unit, motion));
            displayed
                .iter()
                .chain(destroyed)
                .find(|(_, unit, _)| unit.id == id)
        };
        let Some((shooter, DisplayedUnit { kind, .. }, motion)) = find(shot.shooter) else {
            continue;
        };
        let target = match shot.target {
            Target::Unit(id) => find(id).map(|(entity, _, motion)| (entity, motion.centre(1.0))),
            Target::Building(id) => buildings
                .iter()
                .find(|(_, building)| building.id == id)
                .map(|(entity, building)| (entity, building.hit_point(motion.muzzle(*kind, 1.0)))),
        };
        if let Some(target) = target {
            let shooter = (shooter, *kind, motion);
            show_shot(&mut commands, &assets, shot.weapon, shooter, target);
        }
    }
}

fn show_shot(
    commands: &mut Commands,
    assets: &EffectAssets,
    weapon: WeaponKind,
    (shooter, kind, shooter_motion): (Entity, UnitKind, &Motion),
    (target, to): (Entity, Vec3),
) {
    let from = shooter_motion.muzzle(kind, 1.0);
    let bullet = |delay: f32, length: f32| Projectile {
        from,
        to,
        target,
        age: -delay,
        seconds: from.distance(to) / BULLET_SPEED,
        size: Vec2::new(length, 0.05),
        is_rocket: false,
        puffs: 0,
    };
    match weapon {
        WeaponKind::Rifle => {
            commands.trigger(PlaySound::at(Sound::Rifle, from));
            commands.spawn((Particle::flash(from, 0.14, 0.0), assets.body(Paint::Flash)));
            commands.spawn((bullet(0.0, 0.7), assets.body(Paint::PaleTracer)));
        }
        WeaponKind::MachineGun => {
            commands.trigger(PlaySound::at(Sound::MachineGun, from));
            for delay in [0.0, TRACER_INTERVAL] {
                commands.spawn((
                    Particle::flash(from, 0.20, delay),
                    assets.body(Paint::Flash),
                ));
                commands.spawn((bullet(delay, 0.4), assets.body(Paint::AmberTracer)));
            }
        }
        WeaponKind::Rocket => {
            commands.trigger(PlaySound::at(Sound::Rocket, from));
            commands.spawn((Particle::flash(from, 0.30, 0.0), assets.body(Paint::Flash)));
            commands.spawn((
                Projectile {
                    seconds: ROCKET_SECONDS,
                    size: Vec2::new(0.35, 0.10),
                    is_rocket: true,
                    ..bullet(0.0, 0.0)
                },
                assets.body(Paint::Rocket),
            ));
        }
        WeaponKind::Laser => {
            commands.trigger(PlaySound::at(Sound::Laser, from));
            commands.spawn((
                Beam {
                    shooter,
                    kind,
                    target,
                    from,
                    to,
                    age: 0.0,
                },
                assets.body(Paint::Laser),
            ));
        }
    }
}

fn move_projectiles(
    mut commands: Commands,
    time: Res<Time>,
    steps: Res<Time<Fixed>>,
    assets: Res<EffectAssets>,
    motions: Query<&Motion>,
    mut projectiles: Query<(Entity, &mut Projectile, &mut Transform)>,
) {
    for (entity, mut projectile, mut transform) in &mut projectiles {
        if let Ok(target) = motions.get(projectile.target) {
            projectile.to = target.centre(steps.overstep_fraction());
        }
        projectile.age += time.delta_secs();
        let Projectile { from, to, age, .. } = *projectile;
        if age >= projectile.seconds {
            commands.entity(entity).despawn();
            show_impact(&mut commands, &assets, to, projectile.is_rocket);
            continue;
        }
        if age < 0.0 {
            continue;
        }

        let way = to - from;
        let flown = way.length() * age / projectile.seconds;
        let head = from + way.normalize_or_zero() * flown;
        let tail = head - way.normalize_or_zero() * projectile.size.x.min(flown);
        *transform = stretched(tail, head, projectile.size.y);
        while projectile.is_rocket && projectile.puffs as f32 * PUFF_DISTANCE < flown {
            let distance = projectile.puffs as f32 * PUFF_DISTANCE;
            let place = from + way.normalize_or_zero() * distance;
            commands.spawn((Particle::smoke(place), assets.body(Paint::Smoke)));
            projectile.puffs += 1;
        }
    }
}

/// Particles that fly apart evenly in all directions.
struct Burst {
    paint: Paint,
    count: u32,
    /// The slowest and the fastest particle, in cells per second.
    speed: (f32, f32),
    /// Speed upwards as a share of the speed to the side.
    rise: f32,
    size: f32,
    seconds: f32,
    /// In cells per second squared
    gravity: f32,
}

fn show_burst(commands: &mut Commands, assets: &EffectAssets, place: Vec3, burst: &Burst) {
    for number in 0..burst.count {
        let number = number as f32;
        let angle = number / burst.count as f32 * TAU;
        // Multiples of the golden ratio spread evenly without a visible pattern.
        let speed = burst.speed.0.lerp(burst.speed.1, (number * 0.618).fract());
        let particle = Particle {
            from: place,
            velocity: speed * Vec3::new(angle.cos(), burst.rise, angle.sin()),
            gravity: burst.gravity,
            age: 0.0,
            seconds: burst.seconds,
            size: (burst.size, 0.0),
        };
        commands.spawn((particle, assets.body(burst.paint)));
    }
}

fn show_impact(commands: &mut Commands, assets: &EffectAssets, place: Vec3, is_rocket: bool) {
    if !is_rocket {
        commands.spawn((Particle::flash(place, 0.12, 0.0), assets.body(Paint::Flash)));
        return;
    }
    commands.trigger(PlaySound::at(Sound::RocketImpact, place));
    for burst in [
        Burst {
            paint: Paint::AmberTracer,
            count: 6,
            speed: (2.0, 2.0),
            rise: 0.6,
            size: 0.22,
            seconds: 0.25,
            gravity: 0.0,
        },
        Burst {
            paint: Paint::Smoke,
            count: 5,
            speed: (0.8, 0.8),
            rise: 0.6,
            size: 0.30,
            seconds: 0.6,
            gravity: 0.0,
        },
    ] {
        show_burst(commands, assets, place, &burst);
    }
}

/// Explosion of a vehicle or of a part of a building.
pub fn show_explosion(commands: &mut Commands, assets: &EffectAssets, place: Vec3) {
    commands.trigger(PlaySound::at(Sound::Explosion, place));
    commands.spawn((
        Particle::flash(place, 0.9, 0.0),
        assets.body(Paint::Fireball),
    ));
    for burst in [
        Burst {
            paint: Paint::Fireball,
            count: 9,
            speed: (0.6, 2.2),
            rise: 0.8,
            size: 0.50,
            seconds: 0.35,
            gravity: 0.0,
        },
        Burst {
            paint: Paint::Embers,
            count: 11,
            speed: (1.2, 3.0),
            rise: 0.7,
            size: 0.34,
            seconds: 0.5,
            gravity: 0.0,
        },
        Burst {
            paint: Paint::Debris,
            count: 12,
            speed: (1.5, 3.5),
            rise: 1.6,
            size: 0.18,
            seconds: 0.9,
            gravity: 10.0,
        },
        Burst {
            paint: Paint::DarkSmoke,
            count: 10,
            speed: (0.3, 0.8),
            rise: 1.8,
            size: 0.55,
            seconds: 1.2,
            gravity: 0.0,
        },
    ] {
        show_burst(commands, assets, place, &burst);
    }
}

fn move_beams(
    mut commands: Commands,
    time: Res<Time>,
    steps: Res<Time<Fixed>>,
    assets: Res<EffectAssets>,
    motions: Query<&Motion>,
    mut beams: Query<(Entity, &mut Beam, &mut Transform)>,
) {
    for (entity, mut beam, mut transform) in &mut beams {
        if let Ok(shooter) = motions.get(beam.shooter) {
            beam.from = shooter.muzzle(beam.kind, steps.overstep_fraction());
        }
        if let Ok(target) = motions.get(beam.target) {
            beam.to = target.centre(steps.overstep_fraction());
        }
        if beam.age == 0.0 {
            // Glows a little longer than the beam.
            let glow = Particle {
                seconds: 1.5 * BEAM_SECONDS,
                size: (0.35, 0.0),
                ..Particle::flash(beam.to, 0.0, 0.0)
            };
            commands.spawn((glow, assets.body(Paint::Laser)));
        }
        beam.age += time.delta_secs();
        let share = beam.age / BEAM_SECONDS;
        if share >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let thickness = BEAM_THICKNESS.0.lerp(BEAM_THICKNESS.1, share);
        *transform = stretched(beam.from, beam.to, thickness);
    }
}

fn move_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: Query<(Entity, &mut Particle, &mut Transform)>,
) {
    for (entity, mut particle, mut transform) in &mut particles {
        particle.age += time.delta_secs();
        let share = particle.age / particle.seconds;
        if share >= 1.0 {
            commands.entity(entity).despawn();
        } else if share >= 0.0 {
            let size = particle.size.0.lerp(particle.size.1, share);
            let fall = 0.5 * particle.gravity * particle.age * particle.age;
            let mut place = particle.from + particle.velocity * particle.age - fall * Vec3::Y;
            // Debris stays on the ground.
            place.y = place.y.max(0.5 * size);
            *transform = Transform::from_translation(place).with_scale(Vec3::splat(size));
        }
    }
}

/// Places the unit cube so that it reaches from one point to the other.
fn stretched(from: Vec3, to: Vec3, thickness: f32) -> Transform {
    let way = to - from;
    Transform {
        translation: from.midpoint(to),
        rotation: Quat::from_rotation_arc(Vec3::X, way.normalize_or(Vec3::X)),
        scale: Vec3::new(way.length(), thickness, thickness),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sim::simulation::UnitId;

    use super::*;
    use crate::sounds::recording::{record_sounds, take_sounds};

    #[test]
    fn shots_wait_for_the_displayed_units() {
        let shot = Shot {
            shooter: UnitId(0),
            target: Target::Unit(UnitId(1)),
            weapon: WeaponKind::Laser,
        };
        let mut queue = ShotQueue::default();
        assert!(queue.delay(&[shot]).is_empty());
        for _ in 1..SHOT_DELAY_STEPS {
            assert!(queue.delay(&[]).is_empty());
        }
        assert_eq!(queue.delay(&[]), [shot]);
        assert!(queue.delay(&[]).is_empty());
    }

    #[test]
    fn stretched_cube_reaches_from_one_point_to_the_other() {
        let (from, to) = (Vec3::new(1.0, 0.5, 2.0), Vec3::new(-2.0, 0.4, 6.0));
        let transform = stretched(from, to, 0.1);
        for (end, expected) in [(-0.5, from), (0.5, to)] {
            let place = transform.transform_point(Vec3::X * end);
            assert!(place.distance(expected) < 1e-4, "{place}");
        }
    }

    #[test]
    fn every_weapon_shows_its_effect_with_its_sound_and_leaves_nothing_behind() {
        for (weapon, projectiles, beams, sounds) in [
            (WeaponKind::Rifle, 1, 0, vec![Sound::Rifle]),
            (WeaponKind::MachineGun, 2, 0, vec![Sound::MachineGun]),
            (
                WeaponKind::Rocket,
                1,
                0,
                vec![Sound::Rocket, Sound::RocketImpact],
            ),
            (WeaponKind::Laser, 0, 1, vec![Sound::Laser]),
        ] {
            let assets = EffectAssets::default();
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<Time<Fixed>>()
                .insert_resource(assets.clone())
                .add_systems(
                    Update,
                    (move_projectiles, move_beams, move_particles).chain(),
                );
            record_sounds(&mut app);
            let world = app.world_mut();
            let [shooter, target] = [2.0, 7.0].map(|x| {
                let motion = Motion::at_rest(Vec2::new(x, 3.0), 0.0);
                (world.spawn_empty().id(), motion)
            });
            show_shot(
                &mut world.commands(),
                &assets,
                weapon,
                (shooter.0, UnitKind::Vielfrass, &shooter.1),
                (target.0, target.1.centre(1.0)),
            );
            world.flush();
            let count = |world: &mut World| {
                (
                    world.query::<&Projectile>().iter(world).count(),
                    world.query::<&Beam>().iter(world).count(),
                )
            };
            assert_eq!(count(world), (projectiles, beams), "{weapon:?}");

            // Two seconds
            for _ in 0..40 {
                let mut time = world.resource_mut::<Time>();
                time.advance_by(Duration::from_millis(50));
                world.run_schedule(Update);
            }
            let left = world.query::<&Mesh3d>().iter(world).count();
            assert_eq!(left, 0, "{weapon:?}");
            assert_eq!(take_sounds(world), sounds);
        }
    }
}
