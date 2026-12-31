use bevy::prelude::*;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey};

use shared::constants::METRES_PER_UNIT;

use crate::rendering::river::ART_METRES_PER_UNIT;

/// Same fields as in house.wgsl.
#[derive(Clone, Copy, ShaderType)]
pub struct HouseParams {
    metres_per_unit: f32,
    tint: f32,
    pub shown: f32,
    _pad: f32,
}

/// One for all the houses.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct HouseMaterial {
    #[texture(0)]
    #[sampler(1)]
    atlas: Handle<Image>,
    #[uniform(2)]
    pub params: HouseParams,
}

impl HouseMaterial {
    pub fn new(atlas: Handle<Image>) -> Self {
        // The same tint as the trees.
        let params = HouseParams { metres_per_unit: ART_METRES_PER_UNIT, tint: 0.38, shown: 1.0, _pad: 0.0 };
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

    /// For the houses to fade. They still hide each other.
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
        }
        Ok(())
    }
}

/// Same fields as in yard.wgsl.
#[derive(Clone, Copy, ShaderType)]
pub struct YardParams {
    metres_per_unit: f32,
    pub shown: f32,
    _pad: Vec2,
}

/// One for the yards of all the buildings.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct YardMaterial {
    #[uniform(0)]
    pub params: YardParams,
}

impl Default for YardMaterial {
    fn default() -> Self {
        Self { params: YardParams { metres_per_unit: METRES_PER_UNIT, shown: 1.0, _pad: Vec2::ZERO } }
    }
}

impl Material2d for YardMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/yard.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Same fields as in smoke.wgsl.
#[derive(Clone, Copy, ShaderType)]
pub struct SmokeParams {
    pub shown: f32,
    _pad: Vec3,
}

/// One for the smokes of all the buildings.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct SmokeMaterial {
    #[uniform(0)]
    pub params: SmokeParams,
}

impl Default for SmokeMaterial {
    fn default() -> Self {
        Self { params: SmokeParams { shown: 1.0, _pad: Vec3::ZERO } }
    }
}

impl Material2d for SmokeMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/smoke.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/smoke.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// One for all their shadows, see house_shadow.wgsl.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct ShadowMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
}

impl ShadowMaterial {
    pub const ALPHA: f32 = 0.54;
}

impl Default for ShadowMaterial {
    fn default() -> Self {
        // Leaves 70 % of the red and 76 % of the blue of the ground, as in the reference,
        // once blended in linear light.
        Self { color: LinearRgba::new(0.0, 0.007, 0.02, Self::ALPHA) }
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
