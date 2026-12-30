use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::Material2d;

/// One for all the houses.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct HouseMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub atlas: Handle<Image>,
}

impl Material2d for HouseMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/house.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/house.wgsl".into()
    }
}
