//! Which trees a cell grows, from its biome, its temperature and the water next to it.
//! Port of essences() in docs/arbres/reference/planter.py.

use std::collections::HashMap;

use bevy::prelude::*;
use rayon::prelude::*;
use shared::ground::{chance, to_ground};
use shared::{BiomeTypeEnum, Forest, GameState, ShoreType, TreeSpecies, TreeWater, grid::CellData};

use crate::world::resources::WorldGlobalState;

const SEED: i64 = 7;
/// Size of the patches where a species does better, in metres.
const PATCH: f32 = 160.0;
/// Mean age of a wild forest, in years.
const AGE: f32 = 90.0;

/// Plants the cells. The same cell always gets the same forest.
pub fn plant(cells: &mut [CellData], global: &WorldGlobalState, game: &GameState) {
    let layout = &global.grid_config.as_ref().expect("The grid is set with the map").layout;
    let catalogue: HashMap<i16, &TreeSpecies> = game.tree_species.iter().map(|s| (s.id, s)).collect();
    cells.par_iter_mut().for_each(|cell| {
        let center = layout.hex_to_world_pos(cell.cell.to_hex());
        let weights = game.biome_tree_weights.get(&cell.biome.to_id()).map_or(&[][..], Vec::as_slice);
        let candidates = weights.iter().filter_map(|(id, weight)| Some((*catalogue.get(id)?, *weight)));
        let temperature = global.temperature_at(center).unwrap_or(usual_temperature(cell.biome));
        let species = species(candidates, center, cell.biome, temperature, cell.shore_type);

        let draw = |k| chance(&[SEED, cell.cell.q as i64, cell.cell.r as i64, k]);
        cell.forest = (species[0] != 0).then(|| Forest {
            species,
            density: (tree_density(cell.biome) * (0.7 + 0.45 * draw(31))).min(1.0),
            age: (AGE * (0.55 + 0.9 * draw(32))).round() as i16,
        });
    });
}

/// The three species that do best in a cell, the main one first.
fn species<'a>(
    candidates: impl Iterator<Item = (&'a TreeSpecies, f32)>,
    center: Vec2,
    biome: BiomeTypeEnum,
    temperature: f32,
    shore: ShoreType,
) -> [i16; 3] {
    let coast = shore == ShoreType::Shoreline;
    let bank = matches!(shore, ShoreType::Riverbank | ShoreType::Lakebank);
    let mut scores: Vec<(f32, i16)> = candidates
        .map(|(tree, weight)| {
            let water = match tree.water {
                TreeWater::Coast => coast as u8 as f32,
                TreeWater::Bank if bank => 1.6,
                TreeWater::Bank => (biome == BiomeTypeEnum::Wetland && !coast) as u8 as f32,
                TreeWater::Likes if bank => 1.8,
                TreeWater::Likes => 0.7,
                // Salt and wind keep the others away.
                TreeWater::Any if coast => 0.3,
                TreeWater::Any => 1.0,
            };
            let here = 0.15 + patch(to_ground(center), tree.id);
            (weight * climate(tree, temperature) * water * here * here, tree.id)
        })
        .filter(|(score, _)| *score > 0.0)
        .collect();
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    [0, 1, 2].map(|i| scores.get(i).map_or(0, |(_, id)| *id))
}

/// 1 in the range of a species, 0 from two degrees past its ends.
fn climate(tree: &TreeSpecies, temperature: f32) -> f32 {
    let from_ends = (temperature - tree.temp_min_c as f32).min(tree.temp_max_c as f32 - temperature);
    ((from_ends + 2.0) / 4.0).clamp(0.0, 1.0)
}

/// A soft noise from 0 to 1: beech woods here, oak woods there.
fn patch(ground: Vec2, species: i16) -> f32 {
    let p = ground / PATCH;
    let corner = p.floor();
    let t = p - corner;
    let t = t * t * (3.0 - 2.0 * t);
    let at = |i, j| chance(&[SEED, species as i64, corner.x as i64 + i, corner.y as i64 + j]);
    at(0, 0).lerp(at(1, 0), t.x).lerp(at(0, 1).lerp(at(1, 1), t.x), t.y)
}

/// In °C, when the map does not tell.
fn usual_temperature(biome: BiomeTypeEnum) -> f32 {
    use BiomeTypeEnum::*;
    match biome {
        Tundra => -6.0,
        ColdDesert => 0.0,
        Taiga => 1.0,
        TemperateRainForest | Wetland => 9.0,
        TropicalDeciduousForest => 16.0,
        TropicalSeasonalForest => 24.0,
        Savanna => 25.0,
        TropicalRainForest | Desert => 26.0,
        _ => 10.0,
    }
}

/// Share of the places of a cell that have a tree.
pub fn tree_density(biome: BiomeTypeEnum) -> f32 {
    use BiomeTypeEnum::*;
    match biome {
        TemperateRainForest | TropicalRainForest => 1.0,
        // The temperate forest of Ymir.
        TropicalDeciduousForest => 0.85,
        Taiga => 0.8,
        TropicalSeasonalForest => 0.65,
        Wetland => 0.45,
        Desert => 0.3,
        Grassland => 0.16,
        Savanna => 0.13,
        Tundra | ColdDesert => 0.08,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ShoreType::{Lakebank, None as Dry, Riverbank, Shoreline};
    use shared::constants::{HEX_RATIO, HEX_SIZE};

    /// Column, half row, biome id, °C, shore, and what planter.py gives with KM = 108/40.5.
    const CASES: [(i32, i32, i16, f32, ShoreType, [i16; 3]); 12] = [
        (0, 0, 11, 1.0, Dry, [6, 4, 2]),
        (3, -5, 8, 9.0, Dry, [10, 14, 3]),
        (-12, 8, 8, 3.0, Riverbank, [5, 22, 21]),
        (100, -40, 8, 16.0, Dry, [28, 26, 25]),
        (5, 5, 5, 10.0, Shoreline, [3, 19, 18]),
        (5, 5, 10, 9.0, Dry, [21, 22, 9]),
        (7, 1, 10, 9.0, Lakebank, [21, 23, 22]),
        (-20, 30, 4, 25.0, Dry, [29, 30, 31]),
        (2, 2, 3, 26.0, Dry, [0, 0, 0]),
        (2, 2, 3, 26.0, Riverbank, [32, 0, 0]),
        (6000, -7000, 7, 27.0, Shoreline, [37, 24, 34]),
        (1, 1, 12, -6.0, Dry, [8, 0, 0]),
    ];

    #[test]
    fn species_match_the_reference() {
        let data = include_str!("../../../../../tools/game_seed/data/trees.json");
        let data: serde_json::Value = serde_json::from_str(data).unwrap();
        let trees: Vec<TreeSpecies> = serde_json::from_value(data["tree_types"].clone()).unwrap();
        for (column, half_row, biome, temperature, shore, expected) in CASES {
            let weights = data["biome_tree_weights"].as_array().unwrap().iter();
            let candidates = weights.filter(|w| w["biome_id"] == biome).map(|w| {
                let tree = trees.iter().find(|t| w["tree"] == t.slug).unwrap();
                (tree, w["weight"].as_f64().unwrap() as f32)
            });
            let step = Vec2::new(1.5, -(3f32.sqrt()) / 2.0) * HEX_SIZE * HEX_RATIO;
            let center = Vec2::new(column as f32, half_row as f32) * step;
            let biome = BiomeTypeEnum::from_id(biome).unwrap();
            assert_eq!(
                species(candidates, center, biome, temperature, shore),
                expected,
                "{column} {half_row} {biome:?} {temperature} {shore:?}"
            );
        }
    }
}
