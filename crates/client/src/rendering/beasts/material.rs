use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey};

/// One for all the animals.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct BeastMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub atlas: Handle<Image>,
}

impl Material2d for BeastMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/beast.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/beast.wgsl".into()
    }

    /// As the trees: the depth sorts them, whatever they stand behind.
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }

    fn specialize(
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.multisample.alpha_to_coverage_enabled = descriptor.multisample.count > 1;
        if let Some(fragment) = &mut descriptor.fragment {
            for target in fragment.targets.iter_mut().flatten() {
                target.write_mask = ColorWrites::COLOR;
            }
        }
        Ok(())
    }
}

/// One for the badges that take their place from far away.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct BadgeMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub atlas: Handle<Image>,
}

impl Material2d for BadgeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/badge.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
