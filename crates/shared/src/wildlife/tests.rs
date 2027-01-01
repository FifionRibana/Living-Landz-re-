//! The rules against the results of the reference: see `tests/data/wildlife.py`.

use std::collections::HashSet;

use bevy::math::Vec2;
use serde_json::Value;

use super::*;
use crate::grid::{GridCell, GridConfig};

fn file() -> Value {
    serde_json::from_str(include_str!("../../tests/data/wildlife.json")).unwrap()
}

/// As game-seed sends them to the server.
fn species() -> Vec<Species> {
    let mut file: Value =
        serde_json::from_str(include_str!("../../../../tools/game_seed/data/betes.json")).unwrap();
    for row in file["wild"].as_array_mut().unwrap() {
        row["params"] = row.clone();
    }
    serde_json::from_value(file["wild"].take()).unwrap()
}

fn land(row: &Value) -> Land {
    Land {
        biomes: serde_json::from_value(row["biomes"].clone()).unwrap(),
        mean: row["mean"].as_f64().unwrap(),
        cover: row["cover"].as_f64().unwrap_or(1.0),
    }
}

/// The numbers by slug, in the order of the species.
fn numbers(species: &[Species], row: &Value) -> Vec<f64> {
    species.iter().map(|one| row[&one.slug].as_f64().unwrap()).collect()
}

#[test]
fn a_land_feeds_as_many_as_in_the_reference() {
    let species = species();
    for row in file()["capacities"].as_array().unwrap() {
        let one = species.iter().find(|one| row["species"] == *one.slug).unwrap();
        let (found, wanted) = (capacity(one, &land(row)), row["out"].as_f64().unwrap());
        assert!((found - wanted).abs() < 1e-9, "{row}: {found}");
    }
}

#[test]
fn a_zone_changes_from_day_to_day_as_in_the_reference() {
    let species = species();
    for row in file()["zones"].as_array().unwrap() {
        let room: Vec<f64> = species.iter().map(|one| capacity(one, &land(row))).collect();
        let around = numbers(&species, &row["around"]);
        let mut count = numbers(&species, &row["count"]);
        for _ in 0..row["days"].as_u64().unwrap() {
            count = day(&species, &count, &room, &around);
        }
        for (found, wanted) in count.iter().zip(numbers(&species, &row["out"])) {
            assert!((found - wanted).abs() < 1e-9, "{row}: {found} {wanted}");
        }
    }
}

/// The table of `regles.md`: what a hunter leaves of the deer, then what they become.
#[test]
fn a_zone_feeds_one_careful_hunter_not_two() {
    let species = species();
    let valley = serde_json::json!({"biomes": {"TemperateRainForest": 0.55, "Grassland": 0.45}, "mean": 9.0});
    let room: Vec<f64> = species.iter().map(|one| capacity(one, &land(&valley))).collect();
    let deer = species.iter().position(|one| one.slug == "redDeer").unwrap();
    let settled = (0..400).fold(room.clone(), |count, _| day(&species, &count, &room, &room));
    for (killed, left, later) in [(0.1, 26.0, 31.0), (0.25, 14.0, 27.0), (0.5, 0.0, 20.0)] {
        let mut count = settled.clone();
        let mut after = [0.0; 2];
        for (half, killed) in [killed, 0.0].into_iter().enumerate() {
            for _ in 0..120 {
                count = day(&species, &count, &room, &room);
                count[deer] = (count[deer] - killed).max(0.0);
            }
            after[half] = count[deer].round();
        }
        assert_eq!(after, [left, later]);
    }
}

#[test]
fn a_zone_is_a_square_of_24_cells() {
    let layout = GridConfig::default().layout;
    for zone in [Zone { x: 0, y: 0 }, Zone { x: -2, y: 1 }] {
        let cells: HashSet<GridCell> = zone.cells().collect();
        assert_eq!(cells.len(), 24 * 24);
        assert!(cells.iter().all(|cell| Zone::of(*cell) == zone));
        // Upright on the map, not slanted as the axes of the cells.
        let at: Vec<Vec2> = cells.iter().map(|cell| layout.hex_to_world_pos(cell.to_hex())).collect();
        let size = at.iter().copied().reduce(Vec2::max).unwrap() - at.iter().copied().reduce(Vec2::min).unwrap();
        assert!((0.8..1.2).contains(&(size.x / size.y)), "{size}");
        assert_eq!(zone.neighbors().collect::<HashSet<_>>().len(), 8);
    }
    // To the north, as y in the world.
    let y = |zone: Zone| layout.hex_to_world_pos(zone.cells().next().unwrap().to_hex()).y;
    assert!(y(Zone { x: 0, y: 1 }) > y(Zone { x: 0, y: 0 }));
}
