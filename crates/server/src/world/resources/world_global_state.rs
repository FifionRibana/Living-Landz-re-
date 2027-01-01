use bevy::prelude::*;
use image::{ImageBuffer, Luma, Rgba};
use shared::grid::GridConfig;
use shared::{
    BiomeColor, BiomeTypeEnum, TerrainChunkId, TerrainChunkSdfData, constants, find_closest_biome,
};

use super::WorldMaps;
use crate::world::components::shore_distance;

/// Heights that place the shore, as a share of the range of the map (some 10 m). Higher
/// ground pulls no more, or a cliff would push the sea out of its own cells.
const SHORE_RELIEF: f32 = 0.001;

/// The mean of the year where the map tells no temperature, in °C.
const MILD: f64 = 10.0;

/// Pre-computed global data held in server memory.
/// Source images + parameters for on-demand per-chunk generation.
#[derive(Resource)]
pub struct WorldGlobalState {
    /// Map name
    pub map_name: String,

    /// Source images (biome, heightmap, binary)
    pub maps: Option<WorldMaps>,

    /// Source binary map, flipped vertically (NOT upscaled, ~2MB)
    /// Used for per-chunk local upscale + SDF computation
    pub source_binary_flipped: ImageBuffer<Luma<u8>, Vec<u8>>,

    /// Source lake mask, flipped vertically (NOT upscaled, ~2MB)
    pub source_lake_flipped: ImageBuffer<Luma<u8>, Vec<u8>>,

    /// Chunk grid dimensions
    pub n_chunk_x: i32,
    pub n_chunk_y: i32,

    /// World size covered by the maps. Never more than the chunk grid, whose last
    /// chunks may reach past a Ymir map.
    pub map_size: Vec2,

    /// Scale factor
    pub scale: Vec2,

    /// Grid config for hex cell operations
    pub grid_config: Option<GridConfig>,

    /// Source biome map, flipped vertically (NOT upscaled, ~7MB RGBA)
    /// Used by sample_biome_for_chunk to sample at source resolution
    pub source_biome_flipped_rgba: Option<ImageBuffer<Rgba<u8>, Vec<u8>>>,

    /// Enriched heightmap (u16 LE bytes, flipped to match Bevy Y-up).
    /// Used for ShoreType classification based on actual terrain height.
    pub enriched_heightmap: Option<Vec<u8>>,
    pub enriched_heightmap_width: u32,
    pub enriched_heightmap_height: u32,

    /// Effective binary map derived from enriched heightmap (0=water, 255=land).
    /// Same orientation as source_binary_flipped (Bevy Y-up).
    /// Sharp edges — used for gameplay (biome, ShoreType, chunk_has_land).
    pub effective_binary: Option<ImageBuffer<Luma<u8>, Vec<u8>>>,

    /// Smoothed effective binary for rendering SDFs (chunk, ocean, lake).
    /// Gaussian blur on the global image rounds pixel staircases into curves.
    /// No chunk-junction issues since the blur is applied globally before cropping.
    pub effective_binary_smoothed: Option<ImageBuffer<Luma<u8>, Vec<u8>>>,

    /// Normalized sea level in the enriched heightmap (0.0..1.0) — the land/sea
    /// threshold. `0.0` = legacy Azgaar convention (ocean is exactly `0u16`);
    /// on a Ymir map, where 0 m falls in the height range.
    pub water_threshold_norm: f32,

    /// Ymir sea-level coastline polylines in **cell space** (y=0 = south), used to
    /// build the coastal SDF from vectors instead of a smoothed pixel mask (LL-B).
    /// Empty on the Azgaar path (and on Ymir maps without a coastline layer).
    pub coastline_cells: Vec<Vec<[f32; 2]>>,

    /// Ymir resolved per-cell biome ids (`BiomeTypeEnum::to_id() as u8`), grid =
    /// heightmap dims, same row order as `source_biome_flipped_rgba` (LL-C).
    /// `None` on the Azgaar path or Ymir maps without a `biome.u8` layer, in which
    /// case per-chunk biome falls back to `find_closest_biome`.
    pub ymir_biome_ids: Option<Vec<u8>>,

    /// Ymir per-cell **effective** inland-water class (0 land / 1 ocean =
    /// edge-connected sea / 2 inland water = a `lake_mask` drainage lake or an
    /// enclosed below-sea pocket), row 0 = south (grid =
    /// heightmap dims). On the Ymir path this is the authority for the land/sea
    /// split and the lake source: `effective_binary` marks only class 1 as ocean
    /// water, and the lake SDF is built from class-2 cells. `None` on the Azgaar
    /// path or when both hydro layers are absent (then the height threshold is used).
    pub water_class_flipped: Option<Vec<u8>>,

    /// Mean temperature over the year (°C × 100), one point of the Ymir map out of
    /// `TEMPERATURE_STEP` each way. `None` if the map does not have it.
    pub temperature: Option<ImageBuffer<Luma<i16>, Vec<i16>>>,
}

/// The temperature changes slowly: all its points would take 134 MB on an 8192² map.
pub const TEMPERATURE_STEP: u32 = 8;

impl WorldGlobalState {
    /// Generate the effective binary map from the enriched heightmap.
    /// Must be called after enriched_heightmap is populated.
    ///
    /// `smoothed` controls whether the Gaussian-blurred `effective_binary_smoothed`
    /// is produced for render SDFs. The Azgaar path passes `true`; the Ymir path
    /// passes `false` (its coast comes from the vector coastline SDF, so the σ=5
    /// mask blur + re-threshold are skipped — LL-B).
    pub fn build_effective_binary(&mut self, smoothed: bool) {
        let Some(ref hm_data) = self.enriched_heightmap else {
            return;
        };
        let w = self.enriched_heightmap_width as usize;
        let h = self.enriched_heightmap_height as usize;
        let expected_u16_len = w * h * 2;
        let is_u16 = hm_data.len() >= expected_u16_len;

        // Land = normalized height strictly above sea level. For the legacy
        // Azgaar convention `water_threshold_norm == 0.0`, so this reduces to the
        // original "> 0" test; for Ymir it is where 0 m falls in the range.
        let threshold = self.water_threshold_norm;
        let mut effective = ImageBuffer::<Luma<u8>, Vec<u8>>::new(w as u32, h as u32);
        for y in 0..h {
            for x in 0..w {
                let norm = if is_u16 {
                    let idx = (y * w + x) * 2;
                    u16::from_le_bytes([hm_data[idx], hm_data[idx + 1]]) as f32 / 65535.0
                } else {
                    hm_data[y * w + x] as f32 / 255.0
                };
                let is_land = norm > threshold;
                effective.put_pixel(x as u32, y as u32, Luma([if is_land { 255u8 } else { 0u8 }]));
            }
        }
        let land_count = effective.pixels().filter(|p| p[0] > 128).count();
        let total = w * h;
        tracing::info!(
            "✓ Effective binary map generated from enriched heightmap ({}x{}): {} land pixels ({:.1}%)",
            w, h, land_count, land_count as f64 / total as f64 * 100.0
        );
        // Build smoothed version for rendering SDFs (organic coastlines).
        // Applied globally — no chunk-junction issues since both chunks crop
        // from the same blurred image. Skipped on the Ymir path (LL-B): its
        // coastline comes from the vector SDF, not a blurred pixel mask.
        if smoothed {
            let sigma = 5.0f32;
            let radius = (sigma * 2.5).ceil() as i32;
            let ksize = (2 * radius + 1) as usize;
            let mut kernel = vec![0.0f32; ksize];
            let mut ksum = 0.0f32;
            for i in 0..ksize {
                let xf = (i as i32 - radius) as f32;
                kernel[i] = (-xf * xf / (2.0 * sigma * sigma)).exp();
                ksum += kernel[i];
            }
            for v in kernel.iter_mut() { *v /= ksum; }

            let mut tmp = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0f32;
                    for k in -radius..=radius {
                        let sx = (x as i32 + k).clamp(0, w as i32 - 1) as usize;
                        s += (effective.get_pixel(sx as u32, y as u32)[0] as f32 / 255.0)
                            * kernel[(k + radius) as usize];
                    }
                    tmp[y * w + x] = s;
                }
            }
            let mut smoothed_img = ImageBuffer::<Luma<u8>, Vec<u8>>::new(w as u32, h as u32);
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0f32;
                    for k in -radius..=radius {
                        let sy = (y as i32 + k).clamp(0, h as i32 - 1) as usize;
                        s += tmp[sy * w + x] * kernel[(k + radius) as usize];
                    }
                    smoothed_img.put_pixel(x as u32, y as u32, Luma([if s > 0.5 { 255u8 } else { 0u8 }]));
                }
            }
            tracing::info!("✓ Smoothed effective binary for render (sigma={}, {}x{})", sigma, w, h);
            self.effective_binary_smoothed = Some(smoothed_img);
        } else {
            self.effective_binary_smoothed = None;
        }

        self.effective_binary = Some(effective);
    }

    /// In °C.
    pub fn temperature_at(&self, pos: Vec2) -> Option<f32> {
        let map = self.temperature.as_ref()?;
        let size = UVec2::from(map.dimensions());
        let p = (pos / self.map_size * size.as_vec2()).as_uvec2().min(size - 1);
        Some(map.get_pixel(p.x, p.y)[0] as f32 / 100.0)
    }

    /// The same, or a mild one on a map that has none.
    pub fn mean_at(&self, pos: Vec2) -> f64 {
        self.temperature_at(pos).map_or(MILD, f64::from)
    }

    /// What the map says of a place, before the cells there exist. Nothing off the map.
    pub fn biome_at(&self, pos: Vec2) -> Option<BiomeTypeEnum> {
        let map = self.source_biome_flipped_rgba.as_ref()?;
        let size = UVec2::from(map.dimensions());
        let p = pos / self.map_size * size.as_vec2();
        if p.min_element() < 0.0 || p.cmpge(size.as_vec2()).any() {
            return None;
        }
        let p = p.as_uvec2();
        if let Some(ids) = &self.ymir_biome_ids {
            return BiomeTypeEnum::from_id(ids[(p.y * size.x + p.x) as usize] as i16);
        }
        let color = map.get_pixel(p.x, p.y);
        Some(find_closest_biome(&BiomeColor::srgb_u8(color[0], color[1], color[2])))
    }

    /// The one of all the fields of a chunk.
    pub fn chunk_mean(&self, chunk: &TerrainChunkId) -> f64 {
        self.mean_at((Vec2::new(chunk.x as f32, chunk.y as f32) + 0.5) * constants::CHUNK_SIZE)
    }

    /// Distance to the sea, then to the lakes, around one chunk, in world units.
    /// Positive on land. See [`shore_distance`].
    pub fn chunk_shores(&self, chunk_id: &TerrainChunkId) -> Vec<TerrainChunkSdfData> {
        let origin = Vec2::new(chunk_id.x as f32, chunk_id.y as f32) * constants::CHUNK_SIZE;
        let lakes = &self.source_lake_flipped;
        let (lake_w, lake_h) = lakes.dimensions();
        let lake_cell = self.map_size / Vec2::new(lake_w as f32, lake_h as f32);
        let is_lake = |x: i32, y: i32| {
            let x = x.clamp(0, lake_w as i32 - 1) as u32;
            let y = y.clamp(0, lake_h as i32 - 1) as u32;
            lakes.get_pixel(x, y)[0] > 128
        };
        let lake = |x, y| if is_lake(x, y) { -1.0 } else { 1.0 };

        let mask = self.effective_binary.as_ref().unwrap_or(&self.source_binary_flipped);
        let (w, h) = mask.dimensions();
        let cell = self.map_size / Vec2::new(w as f32, h as f32);
        let heights = self
            .enriched_heightmap
            .as_ref()
            .filter(|_| (w, h) == (self.enriched_heightmap_width, self.enriched_heightmap_height));
        // Land above 0, like the height, which places the shore between two cells.
        let sea = |x: i32, y: i32| {
            let x = x.clamp(0, w as i32 - 1) as u32;
            let y = y.clamp(0, h as i32 - 1) as u32;
            let height = heights.map_or(0.0, |data| {
                let i = (y * w + x) as usize * 2;
                u16::from_le_bytes([data[i], data[i + 1]]) as f32 / 65535.0 - self.water_threshold_norm
            });
            let on_lake = || {
                let p = (Vec2::new(x as f32, y as f32) + 0.5) * cell / lake_cell;
                is_lake(p.x as i32, p.y as i32)
            };
            if mask.get_pixel(x, y)[0] > 128 || on_lake() {
                height.clamp(SHORE_RELIEF * 0.1, SHORE_RELIEF)
            } else {
                height.clamp(-SHORE_RELIEF, -SHORE_RELIEF * 0.1)
            }
        };
        vec![
            shore_distance(sea, cell, origin),
            shore_distance(lake, lake_cell, origin),
        ]
    }

    /// Land of one chunk, one pixel per world unit, for its outline.
    pub fn chunk_mask(&self, chunk_id: &TerrainChunkId) -> ImageBuffer<Luma<u8>, Vec<u8>> {
        let mask = self.effective_binary.as_ref().unwrap_or(&self.source_binary_flipped);
        let to_pixel = Vec2::new(mask.width() as f32, mask.height() as f32) / self.map_size;
        let size = constants::CHUNK_SIZE;
        let origin = Vec2::new(chunk_id.x as f32, chunk_id.y as f32) * size;
        ImageBuffer::from_fn(size.x as u32, size.y as u32, |x, y| {
            let p = (origin + Vec2::new(x as f32, y as f32) + 0.5) * to_pixel;
            mask.get_pixel_checked(p.x as u32, p.y as u32).copied().unwrap_or(Luma([0]))
        })
    }

    /// Check if a chunk has any land (quick sample from effective binary or source image)
    pub fn chunk_has_land(&self, chunk_id: &TerrainChunkId) -> bool {
        let chunk_x = chunk_id.x as f32 * constants::CHUNK_SIZE.x;
        let chunk_y = chunk_id.y as f32 * constants::CHUNK_SIZE.y;
        let Vec2 { x: world_w, y: world_h } = self.map_size;

        let offsets = [
            (0.5, 0.5),
            (0.1, 0.1),
            (0.9, 0.1),
            (0.1, 0.9),
            (0.9, 0.9),
            (0.3, 0.3),
            (0.7, 0.7),
            (0.3, 0.7),
            (0.7, 0.3),
        ];

        if let Some(ref eff) = self.effective_binary {
            let eff_w = eff.width();
            let eff_h = eff.height();
            for (fx, fy) in offsets {
                let wx = chunk_x + constants::CHUNK_SIZE.x * fx;
                let wy = chunk_y + constants::CHUNK_SIZE.y * fy;
                let px = (wx / world_w * eff_w as f32) as u32;
                let py = (wy / world_h * eff_h as f32) as u32;
                if px < eff_w && py < eff_h && eff.get_pixel(px, py)[0] > 128 {
                    return true;
                }
            }
            false
        } else {
            // Fallback: source binary map
            let src_w = self.source_binary_flipped.width();
            let src_h = self.source_binary_flipped.height();
            for (fx, fy) in offsets {
                let px = ((chunk_x + constants::CHUNK_SIZE.x * fx) / self.scale.x) as u32;
                let py = ((chunk_y + constants::CHUNK_SIZE.y * fy) / self.scale.y) as u32;
                if px < src_w && py < src_h && self.source_binary_flipped.get_pixel(px, py)[0] > 30 {
                    return true;
                }
            }
            false
        }
    }
}
