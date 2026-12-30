use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, ColorWrites, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey};

use crate::rendering::river::ART_METRES_PER_UNIT;

/// Same fields as in tree.wgsl.
#[derive(Clone, Copy, ShaderType)]
pub struct TreeParams {
    metres_per_unit: f32,
    tint: f32,
    pub shown: f32,
    _pad: f32,
}

/// One for all the trees.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct TreeMaterial {
    #[texture(0, dimension = "2d_array")]
    #[sampler(1)]
    pub atlas: Handle<Image>,
    #[uniform(2)]
    pub params: TreeParams,
}

impl TreeMaterial {
    pub fn new(atlas: Handle<Image>) -> Self {
        let params = TreeParams { metres_per_unit: ART_METRES_PER_UNIT, tint: 0.38, shown: 1.0, _pad: 0.0 };
        TreeMaterial { atlas, params }
    }
}

impl Material2d for TreeMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/tree.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/tree.wgsl".into()
    }

    /// The depth sorts the trees, those in front are drawn first and hide the others.
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }

    fn specialize(
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Soft edges without sorting: a see-through pixel only takes a part of its samples.
        descriptor.multisample.alpha_to_coverage_enabled = descriptor.multisample.count > 1;
        if let Some(fragment) = &mut descriptor.fragment {
            for target in fragment.targets.iter_mut().flatten() {
                target.write_mask = ColorWrites::COLOR;
            }
        }
        Ok(())
    }
}
