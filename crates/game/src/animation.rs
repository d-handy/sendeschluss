//! Lets soldiers walk and wheels turn. The distance that a unit has moved drives everything, so nothing slides.

use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use crate::main_menu::Screen;
use crate::pixel_view::{CAMERA_PITCH_DEGREES, PIXELS_PER_CELL};
use crate::units::{DisplayedUnit, Motion, Travel, place_units};

/// Distance in cells from the hip to the ground, as in `tools/models/units.py`.
const LEG_LENGTH: f32 = 0.32;
/// Largest angle between a leg and the vertical.
const SWING_DEGREES: f32 = 30.0;
/// Slower soldiers take smaller steps, in cells per step of the simulation. On a free road, all are faster.
const FULL_STRIDE_SPEED: f32 = 0.02;

pub struct AnimationPlugin;

impl Plugin for AnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(find_parts).add_systems(
            Update,
            move_parts
                .after(place_units)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

/// Part of a model that moves while the unit drives or walks.
#[derive(Component)]
struct MovingPart {
    unit: Entity,
    kind: PartKind,
    /// Place in the model while the unit stands.
    rest: Transform,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PartKind {
    Wheel,
    LeftLeg,
    RightLeg,
    /// Body of a soldier.
    Body,
}

impl PartKind {
    /// `tools/models/units.py` gives the parts their names.
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "leg_left" => Some(Self::LeftLeg),
            "leg_right" => Some(Self::RightLeg),
            "body" => Some(Self::Body),
            // The surfaces of a part are children with names such as `wheel_front_left.rubber`.
            _ if name.starts_with("wheel_") && !name.contains('.') => Some(Self::Wheel),
            _ => None,
        }
    }

    /// Transform of the part after the unit has travelled so far.
    fn placed(self, rest: Transform, travel: Travel) -> Transform {
        let stride = (travel.speed / FULL_STRIDE_SPEED).min(1.0);
        match self {
            Self::Wheel => {
                // The axle is one radius above the ground.
                let radius = rest.translation.y;
                rest.with_rotation(Quat::from_rotation_z(-travel.distance / radius))
            }
            Self::LeftLeg => rest.with_rotation(leg_rotation(foot(travel.distance), stride)),
            Self::RightLeg => rest.with_rotation(leg_rotation(-foot(travel.distance), stride)),
            Self::Body => {
                // The body is highest while the legs pass each other.
                let is_up = stride > 0.5 && foot(travel.distance).abs() < 0.5;
                let height = if is_up { height_of_one_pixel() } else { 0.0 };
                rest.with_translation(rest.translation + height * Vec3::Y)
            }
        }
    }
}

/// Place of the left foot, from -1 at the back to 1 at the front. On its way back, the foot stays in place on the
/// ground. The right foot is on the opposite side.
fn foot(distance: f32) -> f32 {
    let step = 2.0 * LEG_LENGTH * SWING_DEGREES.to_radians().sin();
    1.0 - 4.0 * ((distance / (2.0 * step)).rem_euclid(1.0) - 0.5).abs()
}

fn leg_rotation(foot: f32, stride: f32) -> Quat {
    let largest = SWING_DEGREES.to_radians().sin();
    Quat::from_rotation_z((stride * largest * foot).asin())
}

/// Height in cells that covers one pixel on screen.
fn height_of_one_pixel() -> f32 {
    1.0 / (PIXELS_PER_CELL as f32 * CAMERA_PITCH_DEGREES.to_radians().cos())
}

fn find_parts(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    units: Query<(), With<DisplayedUnit>>,
    children: Query<&Children>,
    parts: Query<(&Name, &Transform)>,
) {
    if !units.contains(ready.entity) {
        return;
    }
    for part in children.iter_descendants(ready.entity) {
        let Ok((name, rest)) = parts.get(part) else {
            continue;
        };
        if let Some(kind) = PartKind::from_name(name) {
            commands.entity(part).insert(MovingPart {
                unit: ready.entity,
                kind,
                rest: *rest,
            });
        }
    }
}

fn move_parts(
    time: Res<Time<Fixed>>,
    motions: Query<&Motion>,
    mut parts: Query<(&MovingPart, &mut Transform)>,
) {
    for (part, mut transform) in &mut parts {
        if let Ok(motion) = motions.get(part.unit) {
            let travel = motion.travel(time.overstep_fraction());
            transform.set_if_neq(part.kind.placed(part.rest, travel));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;
    use std::fs;
    use std::path::Path;

    use sim::units::UnitKind;

    use super::*;
    use crate::units::model_path;

    const TOLERANCE: f32 = 1e-4;

    fn walking(distance: f32) -> Travel {
        Travel {
            distance,
            speed: FULL_STRIDE_SPEED,
        }
    }

    /// Place of the end of a leg in the model.
    fn end_of(leg: PartKind, travel: Travel) -> Vec3 {
        let hip = Transform::from_xyz(0.0, LEG_LENGTH, 0.0);
        leg.placed(hip, travel)
            .transform_point(-LEG_LENGTH * Vec3::Y)
    }

    #[test]
    fn wheels_roll_as_far_as_the_unit_drives() {
        let axle = Transform::from_xyz(0.7, 0.2, -0.5);
        let travel = Travel {
            distance: 0.2 * FRAC_PI_2,
            speed: 0.1,
        };
        // After a quarter turn, the highest point is at the front.
        let top = PartKind::Wheel
            .placed(axle, travel)
            .transform_point(0.2 * Vec3::Y);
        assert!(top.distance(Vec3::new(0.9, 0.2, -0.5)) < TOLERANCE, "{top}");
    }

    #[test]
    fn one_foot_always_stays_in_place_on_the_ground() {
        for number in 0..20 {
            let distance = 0.05 + 0.32 * number as f32;
            let moved = [PartKind::LeftLeg, PartKind::RightLeg].map(|leg| {
                let way = |distance| end_of(leg, walking(distance)).x + distance;
                (way(distance + 0.1) - way(distance)).abs()
            });
            assert!(moved[0].min(moved[1]) < TOLERANCE, "{moved:?}");
            assert!(moved[0].max(moved[1]) > 0.1, "{moved:?}");
        }
    }

    #[test]
    fn legs_are_opposite_while_walking_and_straight_while_standing() {
        for number in 0..20 {
            let distance = 0.07 * number as f32;
            let left = end_of(PartKind::LeftLeg, walking(distance));
            let right = end_of(PartKind::RightLeg, walking(distance));
            assert!((left.x + right.x).abs() < TOLERANCE, "{left}, {right}");

            let standing = Travel {
                distance,
                speed: 0.0,
            };
            for part in [PartKind::LeftLeg, PartKind::RightLeg] {
                assert!(end_of(part, standing).length() < TOLERANCE);
            }
            let body = PartKind::Body.placed(Transform::IDENTITY, standing);
            assert_eq!(body, Transform::IDENTITY);
        }
    }

    #[test]
    fn surfaces_do_not_move_on_their_own() {
        for (name, kind) in [
            ("wheel_front_left", Some(PartKind::Wheel)),
            ("wheel_front_left.rubber", None),
            ("leg_left.rubber", None),
            ("hull", None),
        ] {
            assert_eq!(PartKind::from_name(name), kind, "{name}");
        }
    }

    #[test]
    fn models_have_the_moving_parts() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let soldier = &["leg_left", "leg_right", "body"][..];
        for (kind, parts) in [
            (UnitKind::Wehrpflichtiger, soldier),
            (UnitKind::Raketentrupp, soldier),
            (
                UnitKind::Spitzmaus,
                &["wheel_front_left", "wheel_rear_right"][..],
            ),
            (
                UnitKind::Hamster,
                &["wheel_front_left", "wheel_middle_right"][..],
            ),
        ] {
            let model = fs::read(assets.join(model_path(kind))).unwrap();
            for part in parts {
                assert!(PartKind::from_name(part).is_some(), "{part}");
                let name = format!("\"name\":\"{part}\"");
                assert!(
                    model
                        .windows(name.len())
                        .any(|text| text == name.as_bytes()),
                    "{kind:?}, {part}"
                );
            }
        }
    }
}
