//! Paints the ground with its roads and the water into two textures, one texel per pixel of the view.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::map::{Map, Terrain};

use super::canal::CanalOutline;
use super::deck;
use super::noise::{cell_noise, smooth_noise};
use crate::pixel_view::{CAMERA_PITCH_DEGREES, PIXELS_PER_CELL};

/// Wetness at which the concrete edge along the canal begins.
const COPING_START: f32 = 0.3;

// The colours and patterns follow `tools/placeholders/scene.py`. All colours are sRGB.

pub fn paint_ground(map: &Map, outline: &CanalOutline, bridges: &[Rect]) -> Image {
    paint(map, |point, grain| {
        if let Some(bridge) = bridges.iter().find(|b| deck(**b).contains(point)) {
            road(point, *bridge)
        } else if outline.wetness(point) > COPING_START {
            coping(point)
        } else {
            grass(point, grain).lerp(Vec3::new(0.33, 0.31, 0.27), 0.5 * rock_share(map, point))
        }
    })
}

pub fn paint_water(map: &Map) -> Image {
    paint(map, |point, _| water(point))
}

/// Calls `colour_at` with the position on the map and a random grain from 0 to 1 for each texel.
fn paint(map: &Map, colour_at: impl Fn(Vec2, f32) -> Vec3) -> Image {
    // The pitched camera shortens the ground, so the texture needs fewer rows than columns per cell.
    let rows_per_cell = PIXELS_PER_CELL as f32 * CAMERA_PITCH_DEGREES.to_radians().sin();
    let width = map.width() as u32 * PIXELS_PER_CELL;
    let height = (map.height() as f32 * rows_per_cell).round() as u32;

    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        for column in 0..width {
            let point = Vec2::new(
                (column as f32 + 0.5) / PIXELS_PER_CELL as f32,
                (row as f32 + 0.5) * map.height() as f32 / height as f32,
            );
            let grain = cell_noise(column as i32, row as i32, 5);
            let [r, g, b] = (colour_at(point, grain).clamp(Vec3::ZERO, Vec3::ONE) * 255.0)
                .to_array()
                .map(|channel| channel.round() as u8);
            data.extend([r, g, b, 255]);
        }
    }

    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn grass(point: Vec2, grain: f32) -> Vec3 {
    let broad = smooth_noise(point.x * 0.22, point.y * 0.22, 1);
    let patches = smooth_noise(point.x * 0.9 + 40.0, point.y * 0.9, 2);
    let colour = if patches + (grain - 0.5) * 0.16 > 0.66 {
        Vec3::new(0.37, 0.37, 0.23)
    } else {
        let t = ((broad - 0.3) / 0.4).clamp(0.0, 1.0);
        Vec3::new(0.26, 0.33, 0.21).lerp(Vec3::new(0.32, 0.37, 0.22), t)
    };
    if grain > 0.94 {
        colour * 1.16
    } else if grain < 0.07 {
        colour * 0.84
    } else {
        colour
    }
}

fn water(point: Vec2) -> Vec3 {
    if smooth_noise(point.x * 0.8 + 3.0, point.y * 4.5, 6) > 0.76 {
        return Vec3::new(0.26, 0.42, 0.50);
    }
    Vec3::new(0.10, 0.20, 0.27) * (0.85 + 0.3 * smooth_noise(point.x * 0.5, point.y * 1.6, 8))
}

fn coping(point: Vec2) -> Vec3 {
    let joint = point.x.rem_euclid(2.0) < 0.08;
    Vec3::new(0.52, 0.53, 0.52) * if joint { 0.75 } else { 1.0 }
}

fn road(point: Vec2, bridge: Rect) -> Vec3 {
    let from_centre = (point.x - bridge.center().x).abs();
    let is_centre_line = from_centre < 0.12;
    let is_lane_dash =
        (from_centre - bridge.width() / 4.0).abs() < 0.07 && point.y.rem_euclid(2.6) < 1.4;
    let colour = if is_centre_line || is_lane_dash {
        Vec3::new(0.74, 0.74, 0.70)
    } else {
        Vec3::new(0.21, 0.22, 0.25) * (0.88 + 0.26 * smooth_noise(point.x * 2.6, point.y * 2.6, 3))
    };
    let joint = point.y.rem_euclid(3.0) < 0.1;
    colour * if joint { 0.6 } else { 1.0 }
}

/// Share of rock in the 3 × 3 cells around a point.
fn rock_share(map: &Map, point: Vec2) -> f32 {
    let (x, y) = (point.x as usize, point.y as usize);
    let rocks = (y.saturating_sub(1)..=y + 1)
        .flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (x, y)))
        .filter(|&(x, y)| map.terrain(x, y) == Some(Terrain::Rock))
        .count();
    rocks as f32 / 9.0
}
