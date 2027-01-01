use std::collections::HashMap;

use super::settings::{KILLS_PER_WOLF, LEFT_WITHOUT_FOOD, PREY, SETTLE, WOLF};
use super::{Species, WILDLIFE};
use crate::BiomeTypeEnum;

/// What a zone offers to the animals.
#[derive(Debug, Clone, PartialEq)]
pub struct Land {
    /// The part of the zone in each biome, from 0 to 1.
    pub biomes: HashMap<BiomeTypeEnum, f64>,
    /// Mean temperature over the year, in °C.
    pub mean: f64,
    /// The part of the forest and of the grass that people have left, from 0 to 1.
    pub cover: f64,
}

/// How many of a species a land feeds.
pub fn capacity(species: &Species, land: &Land) -> f64 {
    let life = &species.params;
    let mild = ((land.mean - life.temp_min_c + 3.0) / 6.0).clamp(0.0, 1.0)
        * ((life.temp_max_c + 3.0 - land.mean) / 6.0).clamp(0.0, 1.0);
    let liked: f64 = land.biomes.iter().map(|(biome, part)| life.biomes.get(biome).unwrap_or(&0.0) * part).sum();
    WILDLIFE.capacity[&species.slug] * (liked / 2.0).min(1.2) * mild * land.cover
}

/// What a day changes in a zone where nobody looks. The numbers follow the order of `species`;
/// `around` is what the neighbours have.
pub fn day(species: &[Species], count: &[f64], capacity: &[f64], around: &[f64]) -> Vec<f64> {
    let is_prey = |one: &Species| PREY.contains(&one.slug.as_str());
    let each = || species.iter().zip(count);
    let prey: f64 = each().filter(|(one, _)| is_prey(one)).map(|(_, n)| n).sum();
    let wolves: f64 = each().filter(|(one, _)| one.slug == WOLF).map(|(_, n)| n).sum();
    each()
        .zip(capacity)
        .zip(around)
        .map(|(((one, &n), &room), &around)| {
            let room = if one.slug == WOLF { room.min(prey / WILDLIFE.prey_per_wolf) } else { room };
            let mut next = if room > 0.0 {
                n + WILDLIFE.growth_per_day[&one.params.diet] * n * (1.0 - n / room.max(0.01))
            } else {
                n * LEFT_WITHOUT_FOOD
            };
            next += WILDLIFE.recolonise_per_day * (around.min(room) - n).max(0.0) * SETTLE;
            next = next.max(0.0);
            if is_prey(one) && prey > 0.0 {
                next = (next - wolves * KILLS_PER_WOLF * n / prey).max(0.0);
            }
            next
        })
        .collect()
}
