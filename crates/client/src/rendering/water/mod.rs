//! Sea and lakes. Each chunk draws its own water, with the fine distance to the shore
//! that also paints its beach. The open sea is one quad under the terrain: it only
//! shows where there is no chunk.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin, MeshMaterial2d};
use shared::TerrainChunkSdfData;
use shared::constants::{CHUNK_SIZE, SHORE_REACH};

use crate::rendering::river::ART_METRES_PER_UNIT;
use crate::state::resources::WorldCache;
use crate::states::AppState;

/// In front of the terrain (−1000) and of the rivers (−600), whose mouths they hide.
const SEA_Z: f32 = -500.0;
const LAKE_Z: f32 = -499.0;
const OPEN_SEA_Z: f32 = -1001.0;

#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
enum Water {
    Sea = 0,
    Lake = 1,
    OpenSea = 2,
}

#[derive(Clone, Copy, ShaderType)]
pub struct WaterParams {
    metres_per_unit: f32,
    reach: f32,
    kind: u32,
    _padding: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct WaterMaterial {
    #[texture(0)]
    #[sampler(1)]
    sdf_texture: Handle<Image>,
    #[uniform(2)]
    params: WaterParams,
}

impl WaterMaterial {
    fn new(sdf_texture: Handle<Image>, water: Water) -> Self {
        Self {
            sdf_texture,
            params: WaterParams {
                metres_per_unit: ART_METRES_PER_UNIT,
                reach: SHORE_REACH * ART_METRES_PER_UNIT,
                kind: water as u32,
                _padding: 0.0,
            },
        }
    }
}

impl Material2d for WaterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wgsl".into()
    }
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Component)]
pub struct OceanEntity;

#[derive(Component)]
pub struct LakeEntity;

#[derive(Component)]
struct OpenSea;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<WaterMaterial>::default())
            .add_systems(Update, spawn_open_sea.run_if(in_state(AppState::InGame)));
    }
}

/// The water of one chunk, as children of its terrain. `shores` holds the distances to
/// the sea and to the lakes, `mesh` and `sdf_texture` are those of the terrain.
pub fn spawn_chunk_water(
    chunk: &mut ChildSpawnerCommands,
    materials: &mut Assets<WaterMaterial>,
    shores: [&TerrainChunkSdfData; 2],
    mesh: &Handle<Mesh>,
    sdf_texture: &Handle<Image>,
    terrain_z: f32,
) {
    // The drawn edge goes a few metres past the shore.
    let has_water = |sdf: &TerrainChunkSdfData| sdf.values.iter().any(|v| *v < 150);
    let mut spawn = |water: Water, z: f32| {
        (
            Mesh2d(mesh.clone()),
            MeshMaterial2d(materials.add(WaterMaterial::new(sdf_texture.clone(), water))),
            Transform::from_xyz(0.0, 0.0, z - terrain_z),
        )
    };
    if has_water(shores[0]) {
        chunk.spawn((OceanEntity, Name::new("Sea"), spawn(Water::Sea, SEA_Z)));
    }
    if has_water(shores[1]) {
        chunk.spawn((LakeEntity, Name::new("Lakes"), spawn(Water::Lake, LAKE_Z)));
    }
}

/// Covers whole chunks: past the map edge, the uv goes over 1 and the sea goes on.
fn spawn_open_sea(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    mut images: ResMut<Assets<Image>>,
    cache: Res<WorldCache>,
    existing: Query<(), With<OpenSea>>,
) {
    let Some(ocean) = cache.get_ocean() else {
        return;
    };
    if !existing.is_empty() {
        return;
    }
    let mut sdf = Image::new(
        Extent3d {
            width: ocean.width as u32,
            height: ocean.height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        ocean.sdf_values.clone(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    sdf.sampler = bevy::image::ImageSampler::linear();

    let map = Vec2::new(ocean.world_width, ocean.world_height);
    let size = (map / CHUNK_SIZE).ceil() * CHUNK_SIZE;
    let (u, v) = (size / map).into();
    // Rectangle starts at the top left corner.
    let mesh = Rectangle::from_size(size)
        .mesh()
        .build()
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[u, v], [0.0, v], [0.0, 0.0], [u, 0.0]],
        );
    commands.spawn((
        OceanEntity,
        OpenSea,
        Name::new("Open sea"),
        Mesh2d(meshes.add(mesh)),
        MeshMaterial2d(materials.add(WaterMaterial::new(images.add(sdf), Water::OpenSea))),
        Transform::from_translation((size / 2.0).extend(OPEN_SEA_Z)),
    ));
}
