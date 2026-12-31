// client/src/rendering/terrain/materials.rs

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d};
use shared::constants::{CHUNK_SIZE, SHORE_REACH};

use crate::rendering::river::ART_METRES_PER_UNIT;
use crate::rendering::terrain::fields::{FieldMap, FieldParams};

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct TerrainMaterial {
    /// Distance to the sea (R) and to the lakes (G), positive on land.
    #[texture(0)]
    #[sampler(1)]
    pub sdf_texture: Handle<Image>,

    #[uniform(3)]
    pub grass_color: LinearRgba,

    #[uniform(4)]
    pub shore_params: ShoreParams,

    // Road bindings (matching terrain_signed_sdf.wgsl)
    #[texture(5)]
    #[sampler(6)]
    pub road_sdf_texture: Handle<Image>,

    #[uniform(7)]
    pub road_params: RoadParams,

    #[uniform(8)]
    pub road_color_light: LinearRgba,

    #[uniform(9)]
    pub road_color_dark: LinearRgba,

    #[uniform(10)]
    pub road_color_tracks: LinearRgba,

    /// Position et taille du chunk dans l'espace monde
    /// Permet au shader de calculer des coordonnées globales continues
    #[uniform(11)]
    pub chunk_info: ChunkInfo,

    // Biome texture (R8: biome ID per pixel)
    #[texture(12)]
    #[sampler(13)]
    pub biome_texture: Handle<Image>,

    #[uniform(14)]
    pub biome_params: BiomeParams,

    // Heightmap texture (R16Unorm: elevation 0-65535)
    #[texture(15)]
    #[sampler(16, sampler_type = "filtering")]
    pub heightmap_texture: Handle<Image>,

    #[uniform(17)]
    pub heightmap_params: HeightmapParams,

    #[uniform(21)]
    pub debug_params: DebugParams,

    /// LL-B: metric scale for physical slope on the Ymir path.
    /// `metres_per_cell == 0.0` selects the legacy (Azgaar) shader slope path.
    #[uniform(24)]
    pub metric_params: MetricParams,

    /// The cells of the fields, two texels for each: see `fields.wgsl`.
    #[texture(25, sample_type = "float", filterable = false)]
    pub fields: Option<Handle<Image>>,

    #[uniform(26)]
    pub field_params: FieldParams,
}

impl TerrainMaterial {
    pub fn show_fields(&mut self, map: Option<&FieldMap>, images: &mut Assets<Image>) {
        self.field_params = map.map(|map| map.params).unwrap_or_default();
        self.fields = map.map(|map| images.add(map.image()));
    }
}

#[derive(Clone, Copy, Default, ShaderType)]
pub struct MetricParams {
    /// Ground metres per source grid cell (0.0 = legacy Azgaar → old slope path).
    pub metres_per_cell: f32,
    /// Metres per one R16 height step (`(max_m - min_m) / 65535`).
    pub metres_per_height_unit: f32,
    /// Normalized sea level (land/sea threshold): 0.0 Azgaar, ~0.5 Ymir.
    pub sea_level_norm: f32,
    /// Cliff/rock onset threshold in degrees (Ymir slope shading).
    pub cliff_threshold_deg: f32,
}

#[derive(Clone, Copy, Default, ShaderType)]
pub struct DebugParams {
    /// 1.0 = slope debug mode enabled, 0.0 = normal rendering
    pub slope_debug: f32,
    pub _padding1: f32,
    pub _padding2: f32,
    pub _padding3: f32,
}

#[derive(Clone, Copy, ShaderType)]
pub struct ShoreParams {
    /// Scale of the drawings, see [`ART_METRES_PER_UNIT`].
    pub metres_per_unit: f32,
    /// Where the distance to the shore stops, in the same metres.
    pub reach: f32,
    /// 1.0 with a shore texture, 0.0 for bare land.
    pub has_shore: f32,
    pub _padding: f32,
}

impl Default for ShoreParams {
    fn default() -> Self {
        Self {
            metres_per_unit: ART_METRES_PER_UNIT,
            reach: SHORE_REACH * ART_METRES_PER_UNIT,
            has_shore: 0.0,
            _padding: 0.0,
        }
    }
}

#[derive(Clone, Copy, Default, ShaderType)]
pub struct RoadParams {
    pub has_roads: f32,
    pub edge_softness: f32,
    pub noise_frequency: f32,
    pub noise_amplitude: f32,
}

#[derive(Clone, Copy, ShaderType)]
pub struct BiomeParams {
    /// 1.0 if biome texture is present, 0.0 otherwise
    pub has_biome: f32,
    pub _padding: f32,
    /// Total world width in pixels (for global UV computation)
    pub world_width: f32,
    /// Total world height in pixels (for global UV computation)
    pub world_height: f32,
}

impl Default for BiomeParams {
    fn default() -> Self {
        Self {
            has_biome: 0.0,
            _padding: 0.0,
            world_width: 1.0,
            world_height: 1.0,
        }
    }
}

#[derive(Clone, Copy, ShaderType)]
pub struct HeightmapParams {
    /// 1.0 if heightmap is present, 0.0 otherwise
    pub has_heightmap: f32,
    /// Light direction angle in radians (azimuth, 0 = east, pi/2 = north)
    pub light_azimuth: f32,
    /// Light elevation angle (0 = horizon, pi/2 = zenith)
    pub light_altitude: f32,
    /// Hillshade intensity (0 = none, 1 = full)
    pub hillshade_strength: f32,
}

impl Default for HeightmapParams {
    fn default() -> Self {
        Self {
            has_heightmap: 0.0,
            light_azimuth: 5.5,   // ~315° = northwest (classic cartography)
            light_altitude: 0.75, // ~43° above horizon
            hillshade_strength: 0.8,
        }
    }
}

/// Informations de positionnement du chunk dans le monde
/// Passées au shader pour que le bruit soit continu entre chunks
#[derive(Clone, Copy, ShaderType)]
pub struct ChunkInfo {
    /// Offset X du chunk dans l'espace monde
    pub world_offset_x: f32,
    /// Offset Y du chunk dans l'espace monde
    pub world_offset_y: f32,
    /// Largeur du chunk en pixels monde
    pub chunk_width: f32,
    /// Hauteur du chunk en pixels monde
    pub chunk_height: f32,
}

impl Default for ChunkInfo {
    fn default() -> Self {
        Self {
            world_offset_x: 0.0,
            world_offset_y: 0.0,
            chunk_width: CHUNK_SIZE.x,
            chunk_height: CHUNK_SIZE.y,
        }
    }
}

impl Default for TerrainMaterial {
    fn default() -> Self {
        Self {
            sdf_texture: Handle::default(),
            grass_color: LinearRgba::new(0.36, 0.52, 0.28, 1.0),
            shore_params: ShoreParams::default(),
            road_sdf_texture: Handle::default(),
            road_params: RoadParams {
                has_roads: 0.0,
                edge_softness: 2.0,
                noise_frequency: 0.15,
                noise_amplitude: 3.0,
            },
            road_color_light: LinearRgba::new(0.76, 0.70, 0.55, 1.0),
            road_color_dark: LinearRgba::new(0.55, 0.48, 0.38, 1.0),
            road_color_tracks: LinearRgba::new(0.40, 0.35, 0.28, 1.0),
            chunk_info: ChunkInfo::default(),
            biome_texture: Handle::default(),
            biome_params: BiomeParams::default(),
            heightmap_texture: Handle::default(),
            heightmap_params: HeightmapParams::default(),
            debug_params: DebugParams::default(),
            metric_params: MetricParams::default(),
            fields: None,
            field_params: FieldParams::default(),
        }
    }
}

impl Material2d for TerrainMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/terrain_signed_sdf_painterly.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
