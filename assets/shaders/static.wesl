// Shows a unit as the static of a television without a signal, until all of its pixels are gone.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    view_transformations::{ndc_to_frag_coord, position_world_to_ndc},
};

struct TelevisionStatic {
    // Place of the unit on the ground
    origin: vec3<f32>,
    // From 0 to 1
    progress: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> television: TelevisionStatic;

// Number of different pictures while the unit dissolves.
const PICTURES: f32 = 14.0;
// Until then, the unit keeps all of its pixels.
const FIRST_GAPS: f32 = 0.2;
// The interference line runs from above the head to below the feet. In pixels, counted down from the origin.
const LINE_START: f32 = -26.0;
const LINE_END: f32 = 8.0;

// PCG hash, from 0 to 1
fn random(seed: u32) -> f32 {
    let state = seed * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967295.0;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Counted from the unit, so that the gaps stay in place while the camera moves.
    let origin = round(ndc_to_frag_coord(position_world_to_ndc(television.origin).xy));
    let pixel = vec2<i32>(floor(in.position.xy) - origin);

    let line = i32(mix(LINE_START, LINE_END, television.progress));
    if pixel.y == line || pixel.y == line + 1 {
        return vec4(1.0);
    }

    let place = bitcast<u32>(pixel.x + 512) + 1024u * bitcast<u32>(pixel.y + 512);
    let gone = (television.progress - FIRST_GAPS) / (1.0 - FIRST_GAPS);
    if random(place) < gone {
        discard;
    }
    let picture = u32(television.progress * PICTURES) + 1u;
    let brightness = random(place + picture * 1048576u);
    return vec4(vec3(step(0.5, brightness) * 0.8 + 0.02), 1.0);
}
