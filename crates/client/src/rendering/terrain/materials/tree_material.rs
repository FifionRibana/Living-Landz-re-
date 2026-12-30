use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d};

/// Images tuned to the ground under them: the trees and the buildings.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct TreeMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub texture: Handle<Image>,
    /// See `ART_METRES_PER_UNIT`.
    #[uniform(2)]
    pub metres_per_unit: f32,
    /// Share of the ground's hue.
    #[uniform(2)]
    pub tint: f32,
    /// Alpha under which nothing is drawn. 0 blends the edges instead.
    #[uniform(2)]
    pub cutoff: f32,
}

impl Material2d for TreeMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/tree_atlas.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/tree_atlas.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        if self.cutoff > 0.0 {
            AlphaMode2d::Opaque // the shader discards
        } else {
            AlphaMode2d::Blend
        }
    }
}