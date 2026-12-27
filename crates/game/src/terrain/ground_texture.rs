//! Paints the ground with its roads and the water into two textures, one texel per pixel of the view.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::map::{Map, Terrain};

use super::canal::CanalOutline;
use super::details::is_blade;
use super::noise::{cell_noise, smooth_noise};
use super::roads::Roads;
use super::woods::is_forest_floor;
use super::{deck, rock_share};
use crate::pixel_view::{CAMERA_PITCH_DEGREES, PIXELS_PER_CELL};

/// Wetness at which the concrete edge along the canal begins.
const COPING_START: f32 = 0.3;

/// The ground under the Flimmer.
const SCORCHED: Vec3 = Vec3::new(0.20, 0.10, 0.22);
/// Share of this colour in the middle of a field.
const LARGEST_SCORCH: f32 = 0.72;

// The colours and patterns follow `tools/placeholders/scene.py`. All colours are sRGB.

pub fn paint_ground(map: &Map, outline: &CanalOutline, bridges: &[Rect], roads: &Roads) -> Image {
    paint(map, |point, grain| {
        if let Some(bridge) = bridges.iter().find(|b| deck(**b).contains(point)) {
            roads.colour_on_bridge(point, *bridge)
        } else if outline.wetness(point) > COPING_START {
            coping(point)
        } else if let Some(colour) = roads.colour_at(point, grain) {
            colour
        } else if is_forest_floor(map, point) {
            grass(point, grain) * 0.7
        } else {
            let ground = if is_blade(point) {
                Vec3::new(0.42, 0.45, 0.25)
            } else {
                grass(point, grain).lerp(Vec3::new(0.33, 0.31, 0.27), 0.5 * rock_share(map, point))
            };
            ground.lerp(SCORCHED, LARGEST_SCORCH * flimmer_share(map, point))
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

/// How much of the surroundings is a Flimmer field, from 0 to 1. The edge is irregular and not bound to the cells.
fn flimmer_share(map: &Map, point: Vec2) -> f32 {
    /// Largest shift of the edge in cells.
    const SHIFT: f32 = 0.4;
    /// Half the width of the edge in cells. Together with the shift, it stays below one cell.
    const BLUR: f32 = 0.55;
    let fields_around = |centre: Vec2, distance: f32| {
        let offsets = [-distance, 0.0, distance];
        let points = offsets
            .iter()
            .flat_map(|&x| offsets.map(|y| centre + Vec2::new(x, y)));
        // Negative numbers become 0.
        points
            .filter(|p| map.terrain(p.x as usize, p.y as usize) == Some(Terrain::Flimmer))
            .count()
    };
    // Most of the ground is far from any field and does not need the noise.
    if fields_around(point, 1.0) == 0 {
        return 0.0;
    }
    let shift = |seed| SHIFT * (2.0 * smooth_noise(point.x * 1.4, point.y * 1.4, seed) - 1.0);
    fields_around(point + Vec2::new(shift(38), shift(39)), BLUR) as f32 / 9.0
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_ground_around_a_field_is_scorched() {
        let map = Map::from_ron(
            r#"(terrain: [".........", ".........", "...***...", "...***...", "...***...", ".........", "........."])"#,
        )
        .unwrap();
        assert_eq!(flimmer_share(&map, Vec2::new(4.5, 3.5)), 1.0);
        for place in [(1.5, 3.5), (7.5, 3.5), (4.5, 0.5), (4.5, 6.5)] {
            assert_eq!(flimmer_share(&map, place.into()), 0.0, "{place:?}");
        }
    }
}
