// Lights a surface like the standard material and darkens its pixels along the outline.

import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::{
        forward_io::{FragmentOutput, VertexOutput},
        mesh_view_bindings::view,
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        view_transformations::{depth_ndc_to_view_z, frag_coord_to_ndc, position_ndc_to_world},
    },
};

// Remaining light on the outline. This is half the brightness in sRGB.
const OUTLINE_LIGHT: f32 = 0.22;
// Surfaces up to this height in cells count as ground: the terrain, the water and the decks of the bridges.
const GROUND_HEIGHT: f32 = 0.03;
// A vertical wall covers this height in cells per pixel, so exactly its lowest row of pixels lies below.
const FOOT_HEIGHT: f32 = 0.05;
// Distance in cells to the ground behind. Rows of pixels on the same wall are closer together.
const MIN_GAP: f32 = 0.1;

fn height(position: vec4<f32>) -> f32 {
    return position_ndc_to_world(frag_coord_to_ndc(position)).y;
}

// Whether the ground lies behind the object, `offset` pixels away. Edges within an object do not count.
fn is_ground_behind(position: vec4<f32>, offset: vec2<f32>) -> bool {
    let first = view.viewport.xy;
    let last = first + view.viewport.zw - 1.0;
    let neighbour = clamp(position.xy + offset, first, last);
    let depth = prepass_depth(vec4(neighbour, position.zw), 0u);
    let gap = depth_ndc_to_view_z(position.z) - depth_ndc_to_view_z(depth);
    return gap > MIN_GAP && height(vec4(neighbour, depth, 1.0)) < GROUND_HEIGHT;
}

fn is_outline(position: vec4<f32>) -> bool {
    let own_height = height(position);
    // The walls of the canal end at the height 0. The margin absorbs rounding errors.
    if own_height < 0.005 {
        return false;
    }
    return own_height < FOOT_HEIGHT
        || is_ground_behind(position, vec2(1.0, 0.0))
        || is_ground_behind(position, vec2(-1.0, 0.0))
        || is_ground_behind(position, vec2(0.0, -1.0));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let pbr_input = pbr_input_from_standard_material(in, is_front);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);

    if is_outline(in.position) {
        out.color = vec4(out.color.rgb * OUTLINE_LIGHT, out.color.a);
    }

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
