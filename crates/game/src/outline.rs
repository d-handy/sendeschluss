//! Material for objects that stand out from the ground by a dark outline.

use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

/// The camera needs a `DepthPrepass`, because the shader compares the depth of neighbouring pixels.
pub type OutlinedMaterial = ExtendedMaterial<StandardMaterial, DarkOutline>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct DarkOutline {}

impl MaterialExtension for DarkOutline {
    fn fragment_shader() -> ShaderRef {
        "shaders/outline.wesl".into()
    }
}

pub struct OutlinePlugin;

impl Plugin for OutlinePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<OutlinedMaterial>::default());
    }
}
