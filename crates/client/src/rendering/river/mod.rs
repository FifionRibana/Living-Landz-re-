//! LL-E stage B: flowing rivers.
//!
//! Reads `rivers.json` client-side and draws each river as a ribbon that follows its
//! channel (see [`ribbon`]). The same meshes are drawn twice: every bank first, then
//! every water surface. Water writes its depth, so where two arms meet the deepest one
//! shows and they blend by themselves. The terrain shader does
//! not need to know there is a river. No-op for maps without a `.ymir` (Azgaar).

pub mod ribbon;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPlugin, MeshMaterial2d};
use shared::river_course::{Ground, trace_rivers};
use shared::rivers::RiverNetwork;
use shared::{BiomeTypeEnum, TerrainGlobalData};

use crate::state::resources::WorldCache;
use crate::states::AppState;
use ribbon::{RibbonTile, extrude};

/// In front of the terrain (−1000) but behind the ocean (−500) and the lakes (−100),
/// so standing water hides the river mouth.
const BANK_Z: f32 = -601.0;
const WATER_Z: f32 = -600.0;

/// Drawing scale, not the game's (1 unit = 1 m on a Ymir map). The art is made for a
/// 43 m hex; a hex is √3 × HEX_SIZE units across. It only sizes sand, gravel, mud and foam.
pub const ART_METRES_PER_UNIT: f32 = 43.0 / (1.732_050_8 * shared::constants::HEX_SIZE);

/// One mesh per tile of this size (world units), so rivers off screen are culled.
pub const TILE_SIZE: f32 = 6000.0;

#[derive(Clone, Copy, ShaderType)]
pub struct RiverParams {
    pub metres_per_unit: f32,
    /// 0 = banks, 1 = water.
    pub water: u32,
    pub _padding: Vec2,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct RiverMaterial {
    #[uniform(0)]
    pub params: RiverParams,
}

impl RiverMaterial {
    fn pass(water: u32) -> Self {
        Self {
            params: RiverParams {
                metres_per_unit: ART_METRES_PER_UNIT,
                water,
                _padding: Vec2::ZERO,
            },
        }
    }
}

impl Material2d for RiverMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/river.wgsl".into()
    }
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
    fn specialize(
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Two arms that meet: the shader puts the deepest water in front.
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_write_enabled = true;
        }
        Ok(())
    }
}

#[derive(Component)]
struct RiverEntity;

pub struct RiverPlugin;

impl Plugin for RiverPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<RiverMaterial>::default())
            .add_systems(Update, spawn_rivers.run_if(in_state(AppState::InGame)));
    }
}

fn read_rivers_file(map_name: &str) -> Option<String> {
    let rel = format!("assets/maps/{map_name}.ymir/rivers.json");
    ["../../", ""]
        .iter()
        .find_map(|base| std::fs::read_to_string(format!("{base}{rel}")).ok())
}

/// Builds the rivers once per map.
fn spawn_rivers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RiverMaterial>>,
    world_cache: Option<Res<WorldCache>>,
    existing: Query<Entity, With<RiverEntity>>,
    mut loaded_for: Local<Option<String>>,
) {
    let Some(terrain) = world_cache.as_ref().and_then(|c| c.get_terrain_global()) else {
        return;
    };
    if loaded_for.as_deref() == Some(terrain.name.as_str()) {
        return;
    }
    *loaded_for = Some(terrain.name.clone());
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let Some(raw) = read_rivers_file(&terrain.name) else {
        return;
    };

    let tiles = build_tiles(&RiverNetwork::parse(&raw), terrain);
    let bank = materials.add(RiverMaterial::pass(0));
    let water = materials.add(RiverMaterial::pass(1));
    let (tile_count, mut vertex_count) = (tiles.len(), 0);
    for tile in tiles.into_values() {
        vertex_count += tile.positions.len();
        let mesh = meshes.add(into_mesh(tile));
        for (name, z, material) in [
            ("River banks", BANK_Z, &bank),
            ("River water", WATER_Z, &water),
        ] {
            commands.spawn((
                RiverEntity,
                Name::new(name),
                Mesh2d(mesh.clone()),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0.0, 0.0, z),
            ));
        }
    }
    info!("Rivers: {vertex_count} vertices in {tile_count} tiles");
}

fn build_tiles(net: &RiverNetwork, terrain: &TerrainGlobalData) -> HashMap<IVec2, RibbonTile> {
    let to_world = |p: [f32; 2]| terrain.cell_to_world(&p);

    let mut tiles = HashMap::default();
    for river in trace_rivers(net, to_world, |p| ground_at(terrain, p)) {
        extrude(&river, ART_METRES_PER_UNIT, TILE_SIZE, &mut tiles);
    }
    tiles
}

/// Slope and biome under a river point.
fn ground_at(terrain: &TerrainGlobalData, p: [f32; 2]) -> Ground {
    let (w, h) = (
        terrain.heightmap_width as i32,
        terrain.heightmap_height as i32,
    );
    let x = p[0].round() as i32;
    let y = p[1].round() as i32;
    let index = |x: i32, y: i32| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
    let height = |x: i32, y: i32| {
        let i = index(x, y) * 2;
        let bytes = terrain.heightmap_values.get(i..i + 2)?;
        terrain.metres_of_height_code(u16::from_le_bytes([bytes[0], bytes[1]]))
    };
    // Water leaves a cell by its lowest neighbour: that drop is the slope of the bed.
    let rapid = height(x, y).map_or(0.0, |here| {
        let drop = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ]
        .iter()
        .filter_map(|(dx, dy)| height(x + dx, y + dy))
        .map(|n| here - n)
        .fold(0.0, f32::max);
        let slope = drop / terrain.metres_per_cell.max(1.0);
        ((slope - 0.01) / 0.05).clamp(0.0, 1.0)
    });
    let biome = terrain
        .biome_values
        .get(index(x, y) * 4)
        .and_then(|v| BiomeTypeEnum::from_id((v / 17) as i16));
    let tint = match biome {
        Some(BiomeTypeEnum::Taiga | BiomeTypeEnum::Wetland) => -1.0,
        Some(BiomeTypeEnum::Savanna | BiomeTypeEnum::Desert) => 1.0,
        _ => 0.0,
    };
    Ground { rapid, tint }
}

/// `s, d` travel in the UVs and the profile in the vertex colour: the stock 2D vertex
/// shader already carries both, so ribbons need no vertex shader of their own.
pub fn into_mesh(tile: RibbonTile) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; tile.positions.len()],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, tile.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, tile.uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, tile.profiles)
    .with_inserted_indices(Indices::U32(tile.indices))
}
