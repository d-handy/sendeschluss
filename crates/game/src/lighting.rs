//! Sun, ambient light and shadows.

use std::f32::consts::PI;

use bevy::camera::Exposure;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;

/// Direction to the evening sun, from the table in `docs/design/interface.md`.
const DUSK_TO_SUN: Vec3 = Vec3::new(-0.85, 0.36, 0.36);

// The design multiplies light and colour in sRGB, Bevy does so in linear space. These linear factors give lit and
// shaded ground the same brightness as in the design.
const DUSK_SUN: LinearRgba = LinearRgba::rgb(0.80, 0.36, 0.17);
const DUSK_AMBIENT: LinearRgba = LinearRgba::rgb(0.31, 0.24, 0.41);

// Share of the light that a matt, horizontal surface shows with Bevy's material model at this camera pitch and sun
// height, measured on a white ground. An ideal matt surface would show 1.0.
const SUN_RESPONSE: f32 = 1.11;
const AMBIENT_RESPONSE: f32 = 0.45;

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        // A brightness of 1 / exposure shows a white surface as white.
        let white = 1.0 / Exposure::default().exposure();
        app.insert_resource(DirectionalLightShadowMap { size: 4096 })
            .insert_resource(GlobalAmbientLight {
                color: DUSK_AMBIENT.into(),
                brightness: white / AMBIENT_RESPONSE,
                ..default()
            })
            .add_systems(Startup, move |mut commands: Commands| {
                commands.spawn((
                    DirectionalLight {
                        color: DUSK_SUN.into(),
                        // A matt surface reflects 1 / π of the light it receives towards the camera.
                        illuminance: PI * white / SUN_RESPONSE,
                        shadow_maps_enabled: true,
                        ..default()
                    },
                    CascadeShadowConfigBuilder {
                        num_cascades: 1,
                        maximum_distance: 60.0,
                        ..default()
                    }
                    .build(),
                    Transform::default().looking_to(-DUSK_TO_SUN, Vec3::Y),
                ));
            });
    }
}
