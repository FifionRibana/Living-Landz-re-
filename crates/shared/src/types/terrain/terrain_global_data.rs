use bincode::{Decode, Encode};

/// Global terrain texture data, sent once per map (not per-chunk).
/// Contains the biome blend texture and heightmap for the entire continent.
/// Used by the terrain shader via world-space UVs.
#[derive(Debug, Clone, Encode, Decode)]
pub struct TerrainGlobalData {
    /// Map name
    pub name: String,

    /// Biome blend texture dimensions
    pub biome_width: u32,
    pub biome_height: u32,

    /// Biome blend texture in RGBA8 format.
    /// R = primary biome ID * 17, G = secondary biome ID * 17,
    /// B = blend factor, A = 255
    pub biome_values: Vec<u8>,

    /// Heightmap dimensions
    pub heightmap_width: u32,
    pub heightmap_height: u32,

    /// Heightmap in R16 format (u16 LE bytes, 0-65535 elevation)
    pub heightmap_values: Vec<u8>,

    /// World size covered by the textures (`uv = world_pos / world_*`). On a Ymir map
    /// this is the exact map size; the last chunks reach slightly further.
    pub world_width: f32,
    pub world_height: f32,

    /// World units per source grid cell (the biome/heightmap grid `scale`). The
    /// cell grid covers `[0, heightmap_dim * world_units_per_cell]`, which equals
    /// `world_*`. `0.0` = unknown/legacy.
    pub world_units_per_cell: f32,

    /// Ground-plane metres per source grid cell (0.0 = unknown / legacy Azgaar).
    pub metres_per_cell: f32,
    /// Metres represented by one R16 height step (0.0 = unknown / legacy Azgaar).
    pub metres_per_height_unit: f32,
    /// Absolute metres at R16 value 0 (offset for `metres = height_min_m + u16 * metres_per_height_unit`).
    pub height_min_m: f32,
    /// Normalized sea level in the R16 range, i.e. the land/sea threshold.
    /// 0.0 = legacy convention (ocean is exactly 0); on a Ymir map, where 0 m falls in the range.
    pub sea_level_norm: f32,

    pub generated_at: u64,
}

impl TerrainGlobalData {
    /// World position of a Ymir map point (`[x, y]`, y=0 = south). Whole
    /// coordinates are points, whose centre is half a cell further.
    #[inline]
    pub fn cell_to_world(&self, cell: &[f32; 2]) -> bevy::math::Vec2 {
        bevy::math::Vec2::new(
            (cell[0] + 0.5) / self.heightmap_width as f32 * self.world_width,
            (cell[1] + 0.5) / self.heightmap_height as f32 * self.world_height,
        )
    }

    /// Decode a stored R16 `heightmap_values` code to absolute metres — **THE**
    /// client-side metric conversion. Mirrors the producer/reader
    /// `HeightField::metres_of_u16` exactly (`height_min_m == min_m`,
    /// `metres_per_height_unit == (max_m − min_m) / 65535`), so any UI showing an
    /// elevation and the sea-level audit agree by construction — there is no
    /// second convention to drift.
    ///
    /// `metres = height_min_m + code · metres_per_height_unit`
    ///
    /// Returns `None` when the map ships no metric scale
    /// (`metres_per_height_unit == 0` — legacy Azgaar), where callers keep their
    /// own normalized display.
    #[inline]
    pub fn metres_of_height_code(&self, code: u16) -> Option<f32> {
        if self.metres_per_height_unit > 0.0 {
            Some(self.height_min_m + code as f32 * self.metres_per_height_unit)
        } else {
            None
        }
    }
}

impl Default for TerrainGlobalData {
    fn default() -> Self {
        Self {
            name: String::new(),
            biome_width: 1,
            biome_height: 1,
            biome_values: vec![5 * 17, 5 * 17, 0, 255],
            heightmap_width: 1,
            heightmap_height: 1,
            heightmap_values: vec![0, 128], // single u16 LE pixel
            world_width: 1.0,
            world_height: 1.0,
            world_units_per_cell: 0.0,
            metres_per_cell: 0.0,
            metres_per_height_unit: 0.0,
            height_min_m: 0.0,
            sea_level_norm: 0.0,
            generated_at: 0,
        }
    }
}
