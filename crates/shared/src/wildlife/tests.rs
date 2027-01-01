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
        assert!(zone.cells().enumerate().all(|(i, cell)| zone.index(cell) == i));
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

fn cell(row: &Value) -> GridCell {
    GridCell { q: row[0].as_i64().unwrap() as i32, r: row[1].as_i64().unwrap() as i32 }
}

fn cells(row: &Value) -> Vec<GridCell> {
    row.as_array().unwrap().iter().map(cell).collect()
}

fn named<'a>(species: &'a [Species], slug: &Value) -> &'a Species {
    species.iter().find(|one| *slug == *one.slug).unwrap()
}

fn ground(name: &Value) -> Ground {
    match name.as_str().unwrap() {
        "forest" => Ground::Forest,
        "meadow" => Ground::Meadow,
        "field_green" => Ground::GreenField,
        "field_ripe" => Ground::RipeField,
        "orchard" => Ground::Orchard,
        "pasture" => Ground::Pasture,
        "coop" => Ground::Coop,
        "hives" => Ground::Hives,
        "village" => Ground::Village,
        "water" => Ground::Water,
        _ => Ground::Bare,
    }
}

fn herd(species: &Species, at: GridCell, hunger: f64) -> Herd {
    Herd {
        id: 1,
        species: species.id,
        count: species.params.group[0],
        cell: at,
        den: at,
        hunger,
        mood: Mood::Rest,
        trace: Vec::new(),
        avoids: Vec::new(),
        arrives_at: 0.0,
        hunts_at: 0.0,
    }
}

const HERE: GridCell = GridCell { q: 0, r: 0 };

fn at(hour: u32, month: u32) -> Moment {
    Moment { hour, month, wolf_moon: false, now: 0.0 }
}

#[test]
fn a_herd_decides_as_in_the_reference() {
    let species = species();
    for row in file()["decisions"].as_array().unwrap() {
        let one = named(&species, &row["species"]);
        let mut walker = herd(one, cell(&row["cell"]), row["hunger"].as_f64().unwrap());
        walker.den = cell(&row["den"]);
        walker.trace = cells(&row["trace"]);
        walker.avoids =
            cells(&row["avoids"]).iter().map(|at| Avoided { q: at.q, r: at.r, until: 1.0 }).collect();
        let around: Vec<GridCell> = std::iter::once(walker.cell).chain(walker.cell.neighbors()).collect();
        let soil = |at| ground(&row["ground"][around.iter().position(|cell| *cell == at).unwrap()]);
        let folk: Vec<Folk> = row["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| Folk {
                cell: cell(&one[0]),
                count: one[1].as_u64().unwrap() as u32,
                torch: one[2].as_bool().unwrap(),
            })
            .collect();
        let others: Vec<(&Species, GridCell)> =
            row["others"].as_array().unwrap().iter().map(|one| (named(&species, &one[0]), cell(&one[1]))).collect();
        let moment = Moment {
            wolf_moon: row["moon"].as_bool().unwrap(),
            ..at(row["hour"].as_u64().unwrap() as u32, row["month"].as_u64().unwrap() as u32)
        };
        let mut draws = row["draws"].as_array().unwrap().iter().map(|draw| draw.as_f64().unwrap());
        let (to, mood) = decide(one, &walker, soil, &folk, &others, &moment, || draws.next().unwrap());
        let wanted = (cell(&row["to"]), serde_json::from_value(row["mood"].clone()).unwrap());
        assert_eq!((to, mood), wanted, "{row}");
        assert_eq!(draws.next(), None, "{row}");
    }
}

#[test]
fn animals_gather_as_in_the_reference() {
    let species = species();
    for row in file()["gatherings"].as_array().unwrap() {
        let one = named(&species, &row["species"]);
        let mut draws = row["draws"].as_array().unwrap().iter().map(|draw| draw.as_f64().unwrap());
        let count = row["count"].as_u64().unwrap() as u16;
        let herds = gather(one, count, &cells(&row["forest"]), &cells(&row["open"]), || draws.next().unwrap());
        let wanted = row["herds"].as_array().unwrap();
        assert_eq!(herds.len(), wanted.len(), "{row}");
        for (herd, wanted) in herds.iter().zip(wanted) {
            assert_eq!((u64::from(herd.count), herd.den), (wanted[0].as_u64().unwrap(), cell(&wanted[1])));
            let hunts = WILDLIFE.hunger_per_day.contains_key(&one.slug);
            let hunger = if hunts { wanted[2].as_f64().unwrap() } else { 0.3 };
            assert!((herd.hunger - hunger).abs() < 1e-9);
        }
    }
}

/// Where `regles.md` and the reference differ.
#[test]
fn wolves_come_at_night_and_a_bear_stands_its_ground() {
    let species = species();
    let one = |slug: &str| species.iter().find(|one| one.slug == slug).unwrap();
    let meets = |slug: &str, hunger: f64, hour: u32, month: u32, count: u32| {
        let folk = [Folk { cell: GridCell { q: 2, r: 0 }, count, torch: false }];
        decide(one(slug), &herd(one(slug), HERE, hunger), |_| Ground::Forest, &folk, &[], &at(hour, month), || 0.5).1
    };
    assert_eq!(meets("wolf", 1.0, 12, 7, 1), Mood::Flee);
    assert_ne!(meets("wolf", 1.0, 23, 7, 1), Mood::Flee);
    assert_eq!(meets("wolf", 1.0, 23, 7, 3), Mood::Flee);
    // Three days without a meal; two in winter.
    let fed = |days: f64| days * WILDLIFE.hunger_per_day["wolf"];
    assert_eq!(meets("wolf", fed(2.5), 23, 7, 1), Mood::Flee);
    assert_ne!(meets("wolf", fed(2.5), 23, 1, 1), Mood::Flee);
    for slug in ["bear", "elephant"] {
        assert_ne!(meets(slug, 0.1, 12, 7, 1), Mood::Flee);
        assert_eq!(meets(slug, 0.1, 12, 7, 3), Mood::Flee);
    }
    assert_eq!(meets("redDeer", 0.3, 18, 7, 1), Mood::Flee);
    assert_eq!(meets("bear", 1.0, 12, 1, 1), Mood::Den);
}

#[test]
fn a_herd_keeps_its_last_twelve_cells() {
    let species = species();
    let mut herd = herd(&species[0], HERE, 0.0);
    for q in 1..=20 {
        herd.go(GridCell { q, r: 0 }, Mood::Roam);
    }
    assert_eq!((herd.trace.len(), herd.trace[0].q, herd.trace[11].q, herd.cell.q), (12, 8, 19, 20));
}
