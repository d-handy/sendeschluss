//! Renders the world at a low resolution, reduces it to a fixed palette and scales it up without smoothing.
//!
//! World units are map cells: x points east, y up and z south.

use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;

use crate::camera::WorldCamera;
use crate::palette;

pub const VIEW_WIDTH: u32 = 960;
pub const VIEW_HEIGHT: u32 = 540;
const VIEW_SIZE: Vec2 = Vec2::new(VIEW_WIDTH as f32, VIEW_HEIGHT as f32);
pub const PIXELS_PER_CELL: u32 = 32;
pub const CAMERA_PITCH_DEGREES: f32 = 50.0;

const CAMERA_FAR: f32 = 80.0;

/// Width and height of the pattern in `palette.wesl`.
const DITHER_PATTERN_SIZE: IVec2 = IVec2::splat(4);

/// Background around the world view and beyond the map.
const SCREEN_EDGE: Color = Color::srgb_u8(0x05, 0x07, 0x0A);

/// Window size for which the interface is designed.
const INTERFACE_SIZE: Vec2 = Vec2::new(1920.0, 1080.0);

pub struct PixelViewPlugin;

impl Plugin for PixelViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<PaletteMaterial>::default())
            .insert_resource(ClearColor(SCREEN_EDGE))
            .init_resource::<ViewLayout>()
            .add_systems(Startup, spawn_cameras)
            .add_systems(Update, fit_view_to_window)
            // After the camera has moved. Otherwise the pattern would lag behind by one picture.
            .add_systems(PostUpdate, fix_dithering_to_map);
    }
}

/// Interface node with the world view. Its children lie over the world.
#[derive(Component)]
pub struct PixelView;

/// Place of the world view in the window.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ViewLayout {
    /// Top left corner in physical pixels.
    corner: Vec2,
    /// Physical pixels per pixel of the world view.
    scale: f32,
    /// Units of the interface per pixel of the world view.
    pub units_per_pixel: f32,
}

impl Default for ViewLayout {
    fn default() -> Self {
        Self {
            corner: Vec2::ZERO,
            scale: 1.0,
            units_per_pixel: 1.0,
        }
    }
}

impl ViewLayout {
    fn new(window_pixels: UVec2, pixels_per_unit: f32) -> Self {
        let scale = integer_scale(window_pixels) as f32;
        Self {
            corner: (window_pixels.as_vec2() - VIEW_SIZE * scale) / 2.0,
            scale,
            units_per_pixel: scale / pixels_per_unit,
        }
    }

    /// Pixel of the world view under a cursor position in physical pixels. Beside the view, it is the closest one.
    pub fn pixel_at(&self, cursor: Vec2) -> Vec2 {
        ((cursor - self.corner) / self.scale)
            .floor()
            .clamp(Vec2::ZERO, VIEW_SIZE - 1.0)
    }
}

/// Shows the world view in the colours of the palette.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct PaletteMaterial {
    #[texture(0)]
    world: Handle<Image>,
    #[texture(1, dimension = "3d")]
    palette: Handle<Image>,
    #[uniform(2)]
    dither_offset: UVec2,
}

impl UiMaterial for PaletteMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/palette.wesl".into()
    }
}

fn spawn_cameras(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PaletteMaterial>>,
) {
    let target =
        Image::new_target_texture(VIEW_WIDTH, VIEW_HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
    let target = images.add(target);

    let camera = WorldCamera::at_start();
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
        camera.transform(),
        camera,
        // For the outlines
        DepthPrepass,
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

    commands.spawn((Camera2d, IsDefaultUiCamera, Msaa::Off));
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
            MaterialNode(materials.add(PaletteMaterial {
                world: target,
                palette: images.add(palette::lookup_table()),
                dither_offset: UVec2::ZERO,
            })),
            Node {
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..default()
            },
        )],
    ));
}

/// Moves the dither pattern together with the map. Otherwise the ground would flicker while the camera moves.
fn fix_dithering_to_map(
    camera: Single<&WorldCamera, Changed<WorldCamera>>,
    view: Single<&MaterialNode<PaletteMaterial>, With<PixelView>>,
    mut materials: ResMut<Assets<PaletteMaterial>>,
) {
    if let Some(mut material) = materials.get_mut(&view.0) {
        let offset = camera.centre_pixel().rem_euclid(DITHER_PATTERN_SIZE);
        material.dither_offset = offset.as_uvec2();
    }
}

fn fit_view_to_window(
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    mut view: Single<&mut Node, With<PixelView>>,
    mut ui_scale: ResMut<UiScale>,
    mut layout: ResMut<ViewLayout>,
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
    let new_layout = ViewLayout::new(window_pixels, pixels_per_unit);
    view.width = px(VIEW_SIZE.x * new_layout.units_per_pixel);
    view.height = px(VIEW_SIZE.y * new_layout.units_per_pixel);
    layout.set_if_neq(new_layout);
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
    fn finds_the_pixel_under_the_cursor() {
        // Scaled twice, the view leaves a border of 320 pixels at the sides and 180 above and below.
        let layout = ViewLayout::new(UVec2::new(2560, 1440), 4.0 / 3.0);
        for (cursor, pixel) in [
            ((320.0, 180.0), (0.0, 0.0)),
            ((323.0, 181.9), (1.0, 0.0)),
            ((2239.0, 1259.0), (959.0, 539.0)),
            ((0.0, 1439.0), (0.0, 539.0)),
        ] {
            assert_eq!(layout.pixel_at(cursor.into()), pixel.into(), "{cursor:?}");
        }
        assert!((layout.units_per_pixel - 1.5).abs() < 1e-4);
    }

    #[test]
    fn scales_by_the_largest_whole_factor_that_fits() {
        for (window, scale) in [
            ((1920, 1080), 2),
            ((1919, 1080), 1),
            ((2560, 1080), 2),
            ((2560, 1440), 2),
            ((3840, 2160), 4),
            ((300, 200), 1),
        ] {
            assert_eq!(integer_scale(window.into()), scale, "{window:?}");
        }
    }
}
