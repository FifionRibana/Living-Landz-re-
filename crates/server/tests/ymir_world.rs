//! Where the 64 × 64 extract lands in the world: every layer must put the same map
//! point at the same place, with the south at the bottom (y = 0).

use std::path::Path;

use bevy::math::Vec2;
use server::world::components::BiomeMeshData;
use server::world::resources::{WorldGlobalState, YmirMap};
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::river_course::{Ground, trace_rivers};
use shared::constants::{CHUNK_SIZE, SHORE_REACH};
use shared::{BiomeTypeEnum, TerrainChunkId, TerrainGlobalData};

const POINT: f32 = 48.828125; // world units between two map points

fn load() -> (YmirMap, WorldGlobalState, TerrainGlobalData) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extract_64.ymir");
    let map = YmirMap::load_dir(&dir).unwrap();
    let (state, terrain) = build_ymir_globals("extract", &map, setup_grid_config(), Vec2::ONE);
    (map, state, terrain.unwrap())
}

/// Map point under a world position, as the terrain shader finds it.
fn texel(terrain: &TerrainGlobalData, world: Vec2) -> usize {
    let x = world.x / terrain.world_width * terrain.heightmap_width as f32;
    let y = world.y / terrain.world_height * terrain.heightmap_height as f32;
    y as usize * terrain.heightmap_width as usize + x as usize
}

#[test]
fn terrain_keeps_the_ymir_rows_and_size() {
    let (map, state, terrain) = load();
    assert_eq!(terrain.world_width, 64.0 * POINT);
    assert_eq!(state.map_size, Vec2::new(terrain.world_width, terrain.world_height));
    // First row = south = bottom of the world.
    let bottom = u16::from_le_bytes([terrain.heightmap_values[0], terrain.heightmap_values[1]]);
    assert_eq!(bottom, map.height.data[0]);
    // The far corner is not stretched to the edge of the last chunk.
    assert!(state.n_chunk_x as f32 * CHUNK_SIZE.x > terrain.world_width);
    let corner = terrain.cell_to_world(&[63.0, 63.0]);
    assert_eq!(corner, Vec2::splat(63.5 * POINT));
    assert_eq!(texel(&terrain, corner), 64 * 64 - 1);
}

#[test]
fn land_is_above_the_sea_level_used_by_shaders() {
    let (map, _, terrain) = load();
    for (i, &class) in map.water_class.iter().enumerate() {
        let height = map.height.data[i] as f32 / 65535.0;
        assert_eq!(class == 0, height > terrain.sea_level_norm, "point {i}");
    }
}

/// Every hexagon carries the biome painted under it, in all chunks.
#[test]
fn hexagons_match_the_painted_terrain() {
    let (map, state, terrain) = load();
    let layout = &state.grid_config.as_ref().unwrap().layout;
    let water = |id: BiomeTypeEnum| matches!(id, BiomeTypeEnum::Ocean | BiomeTypeEnum::DeepOcean);
    let (mut checked, mut wrong) = (0, 0);
    for cy in 0..state.n_chunk_y {
        for cx in 0..state.n_chunk_x {
            let cells = BiomeMeshData::sample_biome_for_chunk(
                state.source_biome_flipped_rgba.as_ref().unwrap(),
                &state.source_binary_flipped,
                &state.source_lake_flipped,
                &state.scale,
                layout,
                &TerrainChunkId { x: cx, y: cy },
                None,
                state.map_size.into(),
                state.water_threshold_norm,
                state.ymir_biome_ids.as_deref(),
            );
            for cell in cells {
                let world = layout.hex_to_world_pos(hexx::Hex::new(cell.cell.q, cell.cell.r));
                if world.x < 0.0
                    || world.y < 0.0
                    || world.x >= terrain.world_width
                    || world.y >= terrain.world_height
                {
                    continue;
                }
                checked += 1;
                let sea = map.water_class[texel(&terrain, world)] == 1;
                wrong += (sea != water(cell.biome)) as usize;
            }
        }
    }
    // A hexagon on the coast takes the majority of its points, not its centre.
    assert!(checked > 3000, "{checked}");
    assert!(wrong * 100 < checked, "{wrong} wrong out of {checked}");
}

/// The beach of a chunk follows the coast drawn by Ymir, up to the last chunk.
#[test]
fn chunk_shore_matches_the_map() {
    let (map, state, terrain) = load();
    let (mut checked, mut wrong) = (0, 0);
    for y in 0..state.n_chunk_y {
        for x in 0..state.n_chunk_x {
            let id = TerrainChunkId { x, y };
            let (sea, mask) = (&state.chunk_shores(&id)[0], state.chunk_mask(&id));
            let last = sea.resolution as usize - 1;
            for (i, &value) in sea.values.iter().enumerate() {
                // The first and last points sit on the edges of the chunk.
                let inside = Vec2::new((i % (last + 1)) as f32, (i / (last + 1)) as f32) / last as f32;
                let inside = (inside * CHUNK_SIZE).min(CHUNK_SIZE - 0.5);
                let world = Vec2::new(x as f32, y as f32) * CHUNK_SIZE + inside;
                if world.x >= terrain.world_width || world.y >= terrain.world_height {
                    continue;
                }
                let land = map.water_class[texel(&terrain, world)] != 1;
                // The heights place the shore between two points of the map, so only
                // look half a cell away from it.
                let distance = (value as f32 / 127.5 - 1.0) * SHORE_REACH;
                checked += 1;
                wrong += (distance.abs() > 35.0 && land != (distance > 0.0)) as usize;
                wrong += (land != (mask.get_pixel(inside.x as u32, inside.y as u32)[0] > 128)) as usize;
            }
        }
    }
    assert!(checked > 50_000, "{checked}");
    // Only rounding on the very edge between two points may differ.
    assert!(wrong * 500 < checked, "{wrong} wrong out of {checked}");
}

/// Cells flagged `River` lie under the water the client draws, and nowhere else.
#[test]
fn river_cells_lie_under_the_drawn_water() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extract_64.ymir");
    let mut map = YmirMap::load_dir(&dir).unwrap();
    map.rivers.segments.iter_mut().for_each(|s| s.width_m = 300.0);
    let (state, terrain) = build_ymir_globals("extract", &map, setup_grid_config(), Vec2::ONE);
    let terrain = terrain.unwrap();
    let to_world = |p: [f32; 2]| terrain.cell_to_world(&p);
    let water = trace_rivers(&map.rivers, to_world, |_| Ground::default()).concat();

    let river = BiomeTypeEnum::River.to_id() as u8;
    let standing = [BiomeTypeEnum::Ocean, BiomeTypeEnum::DeepOcean, BiomeTypeEnum::Lake]
        .map(|b| b.to_id() as u8);
    let mut found = 0;
    for (i, &biome) in state.ymir_biome_ids.as_ref().unwrap().iter().enumerate() {
        let world = to_world([(i % 64) as f32, (i / 64) as f32]);
        // Positive inside the water. The very edge depends on where sections fall.
        let depth = water
            .iter()
            .map(|s| s.half_width - s.pos.distance(world))
            .fold(f32::MIN, f32::max);
        found += (biome == river) as usize;
        assert!(biome != river || depth > -1.0, "dry river at point {i}: {depth}");
        assert!(biome == river || standing.contains(&biome) || depth < 1.0, "river missing at point {i}: {depth}, biome {biome}");
    }
    assert!(found > 50, "{found}");
}
