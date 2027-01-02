//! The rules against the results of the reference: see `tests/data/farming.py`.

use serde_json::Value;

use super::*;
use crate::goods::temperature;
use crate::grid::GridCell;
use crate::{BiomeTypeEnum, TerrainChunkId};

fn file() -> Value {
    serde_json::from_str(include_str!("../../tests/data/farming.json")).unwrap()
}

/// As game-seed sends them to the server: the items have no number here.
pub(super) fn catalogue() -> Farming {
    let mut file: Value =
        serde_json::from_str(include_str!("../../../../tools/game_seed/data/cultures.json")).unwrap();
    for list in ["crops", "orchards"] {
        for row in file[list].as_array_mut().unwrap() {
            row["params"] = row.clone();
            row["item"] = 0.into();
        }
    }
    serde_json::from_value(file).unwrap()
}

impl Farming {
    fn crop(&self, slug: &Value) -> &Crop {
        self.crops.iter().find(|crop| *slug == *crop.slug).unwrap()
    }
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect()
}

fn same(a: f64, b: &Value) {
    assert!((a - b.as_f64().unwrap()).abs() < 1e-9, "{a} {b}");
}

fn field(crop: Option<i16>, state: FieldState, fertility: f64) -> Field {
    Field {
        cell: GridCell { q: 0, r: 0 },
        chunk: TerrainChunkId { x: 0, y: 0 },
        crop,
        farm: None,
        row_angle: 0,
        state,
        growth: 0.0,
        care: 1.0,
        fertility,
        waiting_days: 0.0,
        age_days: 0.0,
        eaten: 0.0,
        fenced: false,
        rotation: vec![],
        computed_at: 0.0,
    }
}

#[test]
fn crops_grow_as_in_the_reference() {
    let farming = catalogue();
    for case in file()["growing"].as_array().unwrap() {
        let [growth, temperature, water] = numbers(&case["in"])[..] else { panic!() };
        match growth_per_day(&farming.crop(&case["crop"]).params, temperature, water) {
            Some(grown) => same((growth + grown).min(1.0), &case["out"]),
            None => assert!(case["out"].is_null()),
        }
        assert_eq!(serde_json::to_value(stage(growth)).unwrap(), case["stage"]);
    }
}

#[test]
fn the_soil_is_that_of_the_reference() {
    let farming = catalogue();
    for case in file()["soil"].as_array().unwrap() {
        let [fertility, days, doses] = numbers(&case["in"])[..] else { panic!() };
        let wheat = Value::from("wheat");
        let crop = farming.crop(if case["crop"].is_null() { &wheat } else { &case["crop"] });
        same(fertility_effect(fertility), &case["effect"]);
        same(restore(fertility, case["crop"].is_null(), days), &case["restored"]);
        same(spread_manure(fertility, doses), &case["manured"]);
        same(after_harvest(fertility, &crop.params), &case["harvested"]);
    }
}

#[test]
fn harvests_and_work_are_those_of_the_reference() {
    let farming = catalogue();
    for case in file()["harvests"].as_array().unwrap() {
        let [fertility, level, care, waited] = numbers(&case["in"])[..] else { panic!() };
        let crop = &farming.crop(&case["crop"]).params;
        let distance = case["distance"].as_u64().unwrap() as u32;
        same(harvest(crop, fertility, level, care, waited), &case["kilos"]);
        same(work_hours(crop, level, distance), &case["hours"]);
        let colour = match reach(distance) {
            Reach::Near => "vert",
            Reach::Far => "jaune",
            Reach::Remote => "rouge",
        };
        assert_eq!(colour, case["reach"]);
    }
    for case in file()["pickings"].as_array().unwrap() {
        let [age, level] = numbers(&case["in"])[..] else { panic!() };
        let mut orchards = farming.orchards.iter();
        let orchard = orchards.find(|orchard| case["orchard"] == *orchard.slug).unwrap();
        let (month, frozen) = (case["month"].as_u64().unwrap() as u32, case["frozen"] == true);
        same(picking(&orchard.params, month, age, level, frozen), &case["kilos"]);
    }
}

/// Whole years of a field, harvested the evening it is ripe: the same harvests, the same days.
#[test]
fn years_of_rotation_are_those_of_the_reference() {
    let farming = catalogue();
    for case in file()["years"].as_array().unwrap() {
        let plants: Vec<Option<&Crop>> = case["rotation"].as_array().unwrap().iter()
            .map(|slug| (!slug.is_null()).then(|| farming.crop(slug)))
            .collect();
        let mut field = field(None, FieldState::Sown, case["start"].as_f64().unwrap());
        let (mut turn, mut harvests) = (0, Vec::new());
        for day in 0..case["days"].as_u64().unwrap() {
            let crop = plants[turn % plants.len()];
            let today = (day % 365 + 1) as f64;
            let climate = Climate {
                mean: case["mean"].as_f64().unwrap(),
                water: ORDINARY_WATER,
                today,
                speed: 1.0,
            };
            field.pass(crop.map(Plant::Crop), &climate, 1.0);
            if field.growth < 1.0 - 1e-9 {
                continue;
            }
            if let Some(crop) = crop {
                harvests.push((day as f64, harvest(&crop.params, field.fertility, 9.0, 1.0, 0.0)));
                field.fertility = after_harvest(field.fertility, &crop.params);
            }
            (field.growth, field.waiting_days) = (0.0, 0.0);
            turn += 1;
        }
        let expected: Vec<_> =
            case["harvests"].as_array().unwrap().iter().map(|one| numbers(one)).collect();
        assert_eq!(harvests.len(), expected.len(), "{}", case["rotation"]);
        for (got, wanted) in harvests.iter().zip(&expected) {
            assert_eq!([got.0, got.1], wanted[..], "{}", case["rotation"]);
        }
        same(field.fertility, &case["fertility"]);
    }
}

/// The player who looks ten times a day and the one who comes back after three months see the
/// same field.
#[test]
fn looking_at_a_field_does_not_change_it() {
    let farming = catalogue();
    let wheat = farming.plant(1);
    let apple = farming.plant(51);
    for (plant, state) in [(wheat, FieldState::Sown), (wheat, FieldState::Cut), (apple, FieldState::Sown), (None, FieldState::Cut)] {
        for speed in [1.0, 20.0] {
            let climate = |today| Climate { mean: 10.0, water: ORDINARY_WATER, today, speed };
            let mut once = field(None, state, 30.0);
            let mut often = once.clone();
            once.pass(plant, &climate(95.3), 90.0);
            for look in 1..=900 {
                often.pass(plant, &climate(5.3 + 0.1 * f64::from(look)), 0.1);
            }
            for (a, b) in [
                (once.growth, often.growth),
                (once.fertility, often.fertility),
                (once.waiting_days, often.waiting_days),
                (once.age_days, often.age_days),
            ] {
                assert!((a - b).abs() < 1e-6, "{a} {b}");
            }
            assert_eq!(once.state, often.state);
        }
    }
}

#[test]
fn only_what_is_sown_grows_and_frost_kills_it() {
    let farming = catalogue();
    let beans = farming.plant(21);
    let summer = Climate { mean: 10.0, water: ORDINARY_WATER, today: 200.0, speed: 1.0 };
    let mut waiting = field(Some(21), FieldState::Ploughed, 50.0);
    waiting.pass(beans, &summer, 10.0);
    assert_eq!(waiting.growth, 0.0);
    assert!((waiting.fertility - 54.5).abs() < 1e-9);

    let mut sown = field(Some(21), FieldState::Sown, 50.0);
    sown.pass(beans, &Climate { mean: 8.0, today: 366.0, ..summer }, 120.0);
    assert_eq!((sown.state, sown.growth), (FieldState::Frozen, 0.0));
    // The soil rests all the same.
    assert_eq!(sown.fertility, 85.0);
}

#[test]
fn the_speed_of_the_development_mode_does_not_change_the_season() {
    let farming = catalogue();
    let climate = |today, speed| Climate { mean: 10.0, water: ORDINARY_WATER, today, speed };
    let mut summer = field(Some(1), FieldState::Sown, 70.0);
    summer.pass(farming.plant(1), &climate(200.5, 100.0), 0.1);
    assert_eq!(summer.growth, 1.0);
    let mut winter = field(Some(1), FieldState::Sown, 70.0);
    winter.pass(farming.plant(1), &climate(20.0, 100.0), 1.0);
    assert_eq!(winter.growth, 0.0);
}

#[test]
fn plants_live_on_land_only() {
    assert_eq!(starting_fertility(BiomeTypeEnum::Grassland), Some(70.0));
    assert_eq!(starting_fertility(BiomeTypeEnum::Ocean), None);
    let known = (0..=16).filter_map(BiomeTypeEnum::from_id).filter_map(starting_fertility);
    assert_eq!(known.count(), FARMING.fertility_start.len());
    // The coldest day of the reference.
    assert_eq!(temperature(10.0, 19.0), 1.0);
}
