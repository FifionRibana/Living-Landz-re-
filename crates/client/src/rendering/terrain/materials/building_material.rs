use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d};

/// The image of a building, tuned to the ground under it.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct BuildingMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub texture: Handle<Image>,
    /// See `ART_METRES_PER_UNIT`.
    #[uniform(2)]
    pub metres_per_unit: f32,
    /// Share of the ground's hue.
    #[uniform(2)]
    pub tint: f32,
}

impl Material2d for BuildingMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/building.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/building.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
