// Draws the world view with ordered dithering and the fixed palette.

import bevy_render::color_operations::linear_to_srgb;
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var world: texture_2d<f32>;
// Holds the palette colour for every combination of red, green and blue.
@group(1) @binding(1) var palette: texture_3d<f32>;
// Keeps the pattern in place on the map while the camera moves.
@group(1) @binding(2) var<uniform> dither_offset: vec2<u32>;

// Difference between the darkest and the brightest point of the pattern, as a share of full brightness.
const DITHER_STRENGTH: f32 = 4.0 / 255.0;

// From -0.5 to 0.5
fn dither(pixel: vec2<u32>) -> f32 {
    var pattern = array<f32, 16>(
        0.0, 8.0, 2.0, 10.0,
        12.0, 4.0, 14.0, 6.0,
        3.0, 11.0, 1.0, 9.0,
        15.0, 7.0, 13.0, 5.0,
    );
    let place = (pixel + dither_offset) % vec2(4u);
    return (pattern[place.y * 4u + place.x] + 0.5) / 16.0 - 0.5;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let size = textureDimensions(world);
    let pixel = min(vec2<u32>(in.uv * vec2<f32>(size)), size - vec2(1u));
    let light = textureLoad(world, pixel, 0).rgb;
    let colour = saturate(linear_to_srgb(light) + dither(pixel) * DITHER_STRENGTH);

    let steps = textureDimensions(palette);
    let entry = min(vec3<u32>(colour * vec3<f32>(steps)), steps - vec3(1u));
    return vec4(textureLoad(palette, entry, 0).rgb, 1.0);
}
