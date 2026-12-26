//! Renders the world at a low resolution and scales it up without smoothing.
//!
//! World units are map cells: x points east, y up and z south.

use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::ImageSampler;
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;

pub const VIEW_WIDTH: u32 = 640;
pub const VIEW_HEIGHT: u32 = 360;
pub const PIXELS_PER_CELL: u32 = 16;
pub const CAMERA_PITCH_DEGREES: f32 = 50.0;

/// Point on the ground in the centre of the view: the left bridge of the map.
const FOCUS: Vec3 = Vec3::new(37.0, 0.0, 47.8);
const CAMERA_DISTANCE: f32 = 40.0;
const CAMERA_FAR: f32 = 80.0;

/// Window size for which the interface is designed.
const INTERFACE_SIZE: Vec2 = Vec2::new(1920.0, 1080.0);

pub struct PixelViewPlugin;

impl Plugin for PixelViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_cameras)
            .add_systems(Update, fit_view_to_window);
    }
}

#[derive(Component)]
struct PixelView;

fn spawn_cameras(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut target =
        Image::new_target_texture(VIEW_WIDTH, VIEW_HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
    target.sampler = ImageSampler::nearest();
    let target = images.add(target);

    let pitch = CAMERA_PITCH_DEGREES.to_radians();
    let towards_camera = Vec3::new(0.0, pitch.sin(), pitch.cos());
    let cells_per_pixel = 1.0 / PIXELS_PER_CELL as f32;
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderTarget::from(target.clone()),
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed {
                width: VIEW_WIDTH as f32 * cells_per_pixel,
                height: VIEW_HEIGHT as f32 * cells_per_pixel,
            },
            far: CAMERA_FAR,
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_translation(FOCUS + towards_camera * CAMERA_DISTANCE)
            .looking_at(FOCUS, Vec3::Y),
        // Smoothed edges and tone mapping would blur the pixels and shift the colours of the design.
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        Bloom {
            intensity: 0.3,
            // Only surfaces brighter than white glow.
            prefilter: BloomPrefilter {
                threshold: 1.0,
                threshold_softness: 0.0,
            },
            composite_mode: BloomCompositeMode::Additive,
            ..Bloom::OLD_SCHOOL
        },
    ));

    commands.spawn((
        Camera2d,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        IsDefaultUiCamera,
        Msaa::Off,
    ));
    commands.spawn((
        Node {
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            PixelView,
            ImageNode::new(target).with_mode(NodeImageMode::Stretch),
            Node {
                flex_shrink: 0.0,
                ..default()
            },
        )],
    ));
}

fn fit_view_to_window(
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    mut view: Single<&mut Node, With<PixelView>>,
    mut ui_scale: ResMut<UiScale>,
) {
    if !window.is_changed() {
        return;
    }
    let window_pixels = window.physical_size();
    if window_pixels.min_element() == 0 {
        return;
    }
    let pixels_per_unit = (window_pixels.as_vec2() / INTERFACE_SIZE).min_element();
    ui_scale.0 = pixels_per_unit / window.scale_factor();

    // The world keeps whole factors, whatever the scale of the interface.
    let scale = integer_scale(window_pixels);
    view.width = px((VIEW_WIDTH * scale) as f32 / pixels_per_unit);
    view.height = px((VIEW_HEIGHT * scale) as f32 / pixels_per_unit);
}

/// Largest whole factor at which the view fits into the window, but at least 1.
fn integer_scale(window_pixels: UVec2) -> u32 {
    (window_pixels.x / VIEW_WIDTH)
        .min(window_pixels.y / VIEW_HEIGHT)
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_by_the_largest_whole_factor_that_fits() {
        for (window, scale) in [
            ((1920, 1080), 3),
            ((1280, 720), 2),
            ((1919, 1080), 2),
            ((2560, 1080), 3),
            ((300, 200), 1),
        ] {
            assert_eq!(integer_scale(window.into()), scale, "{window:?}");
        }
    }
}
