//! A zone asleep: only numbers in the database, and what the map says of its land.

use std::collections::{HashMap, HashSet};

use shared::BiomeTypeEnum;
use shared::grid::GridCell;
use shared::wildlife::{Ground, Land, Species, Zone, capacity, day};
use sqlx::PgConnection;

use crate::database::tables::{Written, load_populations, save_population, taken_cells};
use crate::world::components::tree_density;
use crate::world::resources::WorldGlobalState;

/// What a zone offers, as the map tells: its cells may not exist yet.
pub fn survey(world: &WorldGlobalState, zone: Zone, taken: &HashSet<GridCell>) -> Land {
    let layout = &world.grid_config.as_ref().expect("the grid is set with the map").layout;
    let mut biomes: HashMap<BiomeTypeEnum, f64> = HashMap::new();
    let (mut all, mut ground, mut mean) = (0.0, 0.0, 0.0);
    for cell in zone.cells() {
        let pos = layout.hex_to_world_pos(cell.to_hex());
        let biome = world.biome_at(pos).unwrap_or(BiomeTypeEnum::Undefined);
        *biomes.entry(biome).or_default() += 1.0;
        all += 1.0;
        mean += world.mean_at(pos);
        ground += f64::from(!is_water(biome));
    }
    biomes.values_mut().for_each(|part| *part /= all);
    let cover = if ground > 0.0 { (1.0 - taken.len() as f64 / ground).max(0.0) } else { 0.0 };
    Land { biomes, mean: mean / all, cover }
}

fn is_water(biome: BiomeTypeEnum) -> bool {
    use BiomeTypeEnum::*;
    matches!(biome, Undefined | Ocean | DeepOcean | Lake | River)
}

/// The soil of the cells of a zone, in their order, before people.
pub fn soil(world: &WorldGlobalState, zone: Zone) -> Vec<Ground> {
    let layout = &world.grid_config.as_ref().expect("the grid is set with the map").layout;
    let of = |biome| match biome {
        _ if is_water(biome) => Ground::Water,
        _ if tree_density(biome) >= 0.5 => Ground::Forest,
        _ => Ground::Meadow,
    };
    let biome = |cell: GridCell| world.biome_at(layout.hex_to_world_pos(cell.to_hex()));
    zone.cells().map(|cell| of(biome(cell).unwrap_or(BiomeTypeEnum::Undefined))).collect()
}

/// How many of each species live in a zone today, in the order of `species`. The days gone by
/// since it was last open are counted and written. `speed` makes them longer, for the tests.
pub async fn open_zone(
    db: &mut PgConnection,
    world: &WorldGlobalState,
    species: &[Species],
    zone: Zone,
    speed: f64,
) -> Result<Vec<f64>, sqlx::Error> {
    let written = load_populations(db, zone).await?;
    let days = written.get(&zone).map_or(0, |zone| (zone.days as f64 * speed) as u32);
    let (mut count, room, around) = look(db, world, species, zone, &written).await?;
    for _ in 0..days {
        count = day(species, &count, &room, &around);
    }
    if days > 0 || !written.contains_key(&zone) {
        save_population(db, zone, species, &count).await?;
    }
    Ok(count)
}

/// What some days bring to a zone where herds walk.
pub async fn grow_zone(
    db: &mut PgConnection,
    world: &WorldGlobalState,
    species: &[Species],
    zone: Zone,
    mut count: Vec<f64>,
    days: u32,
) -> Result<Vec<f64>, sqlx::Error> {
    let written = load_populations(db, zone).await?;
    let (_, room, around) = look(db, world, species, zone, &written).await?;
    for _ in 0..days {
        count = day(species, &count, &room, &around);
    }
    Ok(count)
}

/// What a zone had when it was last written, what its land feeds, and what the zones around have.
async fn look(
    db: &mut PgConnection,
    world: &WorldGlobalState,
    species: &[Species],
    zone: Zone,
    written: &HashMap<Zone, Written>,
) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>), sqlx::Error> {
    let taken = taken_cells(db, zone).await?;
    let nobody = HashSet::new();
    // What is written there, or else what the land feeds.
    let read = |at: Zone, room: &[f64]| -> Vec<f64> {
        let known = |one: &Species| written.get(&at).and_then(|zone: &Written| zone.count.get(&one.id));
        species.iter().zip(room).map(|(one, &room)| known(one).copied().unwrap_or(room)).collect()
    };
    let room_of = |land: Land| -> Vec<f64> { species.iter().map(|one| capacity(one, &land)).collect() };

    let room = room_of(survey(world, zone, &taken));
    let mut around = vec![0.0; species.len()];
    for at in zone.neighbors() {
        let there = read(at, &room_of(survey(world, at, &nobody)));
        around.iter_mut().zip(there).for_each(|(sum, n)| *sum += n / 8.0);
    }
    Ok((read(zone, &room), room, around))
}
