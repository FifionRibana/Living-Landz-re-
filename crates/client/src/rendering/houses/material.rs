use bevy::prelude::*;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey};

use crate::rendering::river::ART_METRES_PER_UNIT;

/// Same fields as in house.wgsl.
#[derive(Clone, Copy, ShaderType)]
struct HouseParams {
    metres_per_unit: f32,
    tint: f32,
    _pad: Vec2,
}

/// One for all the houses.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct HouseMaterial {
    #[texture(0)]
    #[sampler(1)]
    atlas: Handle<Image>,
    #[uniform(2)]
    params: HouseParams,
}

impl HouseMaterial {
    pub fn new(atlas: Handle<Image>) -> Self {
        // The same tint as the trees.
        let params = HouseParams { metres_per_unit: ART_METRES_PER_UNIT, tint: 0.38, _pad: Vec2::ZERO };
        HouseMaterial { atlas, params }
    }
}

impl Material2d for HouseMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/house.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/house.wgsl".into()
    }
}

/// One for all their shadows, see house_shadow.wgsl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct ShadowMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
}

impl Default for ShadowMaterial {
    fn default() -> Self {
        // Leaves 70 % of the red and 76 % of the blue of the ground, as in the reference,
        // once blended in linear light.
        Self { color: LinearRgba::new(0.0, 0.007, 0.02, 0.54) }
    }
}

impl Material2d for ShadowMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/house_shadow.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_write_enabled = true;
            depth.depth_compare = CompareFunction::Greater;
        }
        Ok(())
    }
}
