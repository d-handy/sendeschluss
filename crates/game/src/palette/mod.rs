//! The fixed palette of the world view.

mod colours;

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use self::colours::COLOURS;

/// Steps per colour channel in the lookup table.
const STEPS: u32 = 64;

/// A colour in sRGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rgb {
    red: u8,
    green: u8,
    blue: u8,
}

impl Rgb {
    /// Reads a colour that is written as 0xRRGGBB.
    fn from_hex(hex: u32) -> Self {
        let [_, red, green, blue] = hex.to_be_bytes();
        Self { red, green, blue }
    }
}

/// Measures how different two colours look. Equal colours have the distance 0.
fn distance(a: Rgb, b: Rgb) -> i32 {
    let difference = |a: u8, b: u8| i32::from(a) - i32::from(b);
    let red = difference(a.red, b.red);
    let green = difference(a.green, b.green);
    let blue = difference(a.blue, b.blue);

    let brightness = red.pow(2) + green.pow(2) + blue.pow(2);
    let hue = (red - green).pow(2) + (green - blue).pow(2) + (blue - red).pow(2);
    // A wrong hue is more noticeable than a wrong brightness: grey rock must not turn green.
    brightness + 2 * hue
}

/// Returns the colour of the palette that is most similar to `colour`.
fn nearest(colour: Rgb, palette: &[Rgb]) -> Rgb {
    palette
        .iter()
        .copied()
        .min_by_key(|&candidate| distance(colour, candidate))
        .expect("the palette has colours")
}

/// Holds the palette colour for every combination of red, green and blue, so that the graphics card only has to look it
/// up.
pub fn lookup_table() -> Image {
    let palette = COLOURS.map(Rgb::from_hex);
    // The middle of a step stands for all its values.
    let middle = |step: u32| ((2 * step + 1) * 128 / STEPS) as u8;

    let mut data = Vec::with_capacity((STEPS * STEPS * STEPS * 4) as usize);
    for blue in 0..STEPS {
        for green in 0..STEPS {
            for red in 0..STEPS {
                let colour = Rgb {
                    red: middle(red),
                    green: middle(green),
                    blue: middle(blue),
                };
                let Rgb { red, green, blue } = nearest(colour, &palette);
                data.extend([red, green, blue, 255]);
            }
        }
    }
    Image::new(
        Extent3d {
            width: STEPS,
            height: STEPS,
            depth_or_array_layers: STEPS,
        },
        TextureDimension::D3,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_colours_have_no_distance() {
        let olive = Rgb::from_hex(0x6B7A54);
        assert_eq!(distance(olive, olive), 0);
    }

    #[test]
    fn a_wrong_hue_counts_more_than_a_wrong_brightness() {
        let grey = Rgb::from_hex(0x505050);
        let lighter = Rgb::from_hex(0x5A5A5A);
        let greener = Rgb::from_hex(0x505A50);
        assert!(distance(grey, greener) > distance(grey, lighter));
    }

    #[test]
    fn distance_is_the_same_in_both_directions() {
        let black = Rgb::from_hex(0x000000);
        let white = Rgb::from_hex(0xFFFFFF);
        assert_eq!(distance(black, white), 3 * 255 * 255);
        assert_eq!(distance(white, black), 3 * 255 * 255);
    }

    #[test]
    fn finds_the_most_similar_colour() {
        let palette = [0x000000, 0xFF0000, 0x0000FF].map(Rgb::from_hex);
        for (colour, expected) in [
            (0x201010, 0x000000),
            (0xC03020, 0xFF0000),
            (0x3040D0, 0x0000FF),
        ] {
            assert_eq!(
                nearest(Rgb::from_hex(colour), &palette),
                Rgb::from_hex(expected),
                "{colour:06X}"
            );
        }
    }

    #[test]
    fn keeps_the_colours_of_the_palette() {
        let palette = COLOURS.map(Rgb::from_hex);
        for colour in palette {
            assert_eq!(nearest(colour, &palette), colour);
        }
    }

    #[test]
    fn team_colours_stay_recognisable_at_any_time_of_day() {
        // Team plates in the sun and in the shade in the morning, at noon, at dusk and at night, from
        // tools/palette/palette.py
        let blue = [
            0x184DE7, 0x0D309F, 0x257AFF, 0x0E3295, 0x1947E1, 0x1034BC, 0x0F3AEE, 0x0A258C,
        ];
        let red = [
            0xD82D27, 0x7A1C1B, 0xFF4739, 0x831D19, 0xE42A26, 0x8E1E20, 0x852228, 0x5C1518,
        ];
        let palette = COLOURS.map(Rgb::from_hex);
        // Dithering changes a colour by up to 2.
        for change in -2..=2 {
            let shown = |hex| {
                let Rgb { red, green, blue } = Rgb::from_hex(hex);
                let [red, green, blue] =
                    [red, green, blue].map(|channel| channel.saturating_add_signed(change));
                nearest(Rgb { red, green, blue }, &palette)
            };
            for plate in blue {
                let shown = shown(plate);
                assert!(
                    shown.blue / 2 > shown.red.max(shown.green),
                    "{plate:06X} becomes {shown:?}"
                );
            }
            for plate in red {
                let shown = shown(plate);
                assert!(
                    shown.red / 2 > shown.green.max(shown.blue),
                    "{plate:06X} becomes {shown:?}"
                );
            }
        }
    }
}
