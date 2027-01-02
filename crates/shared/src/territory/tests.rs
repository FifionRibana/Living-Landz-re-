use std::collections::HashMap;

use serde::Deserialize;

use super::*;
use crate::grid::GridCell;
use crate::{BiomeTypeEnum, BuildingTypeEnum};

/// Made by `tests/data/territory.py` with the reference.
#[derive(Deserialize)]
struct Reference {
    worlds: Vec<World>,
    market: Vec<Market>,
    phrases: HashMap<String, String>,
}

#[derive(Deserialize)]
struct World {
    name: String,
    rank: Rank,
    cells: Vec<(i32, i32, i16, u8, Option<String>, u8, u8)>,
    asked: Vec<(i32, i32)>,
    /// A letter for each cell asked.
    answers: HashMap<String, String>,
    isolated: Vec<(i32, i32)>,
}

#[derive(Deserialize)]
struct Market {
    cells: u32,
    lost: f64,
    way: String,
}

fn reference() -> Reference {
    serde_json::from_str(include_str!("../../tests/data/territory.json")).unwrap()
}

fn named(slug: &str) -> Option<BuildingTypeEnum> {
    BuildingTypeEnum::iter().find(|kind| settings::slug(*kind) == slug)
}

impl World {
    fn land(&self) -> HashMap<GridCell, Land> {
        let cells = self.cells.iter().map(|(q, r, biome, owner, built, field, street)| {
            let land = Land {
                biome: BiomeTypeEnum::from_id(*biome).unwrap_or(BiomeTypeEnum::TemperateRainForest),
                owner: [Owner::Nobody, Owner::Us, Owner::Another][usize::from(*owner)],
                built: built.as_deref().map(|slug| named(slug).unwrap()),
                field: *field == 1,
                street: *street == 1,
            };
            (GridCell { q: *q, r: *r }, land)
        });
        cells.collect()
    }
}

fn letter(answer: Result<(), Refusal>) -> char {
    match answer {
        Ok(()) => '.',
        Err(Refusal::Unknown) => 'U',
        Err(Refusal::Water) => 'W',
        Err(Refusal::OtherDomain) => 'D',
        Err(Refusal::Outside) => 'O',
        Err(Refusal::Occupied) => 'B',
        Err(Refusal::Rank(_)) => 'R',
        Err(Refusal::Ground(_)) => 'G',
        Err(Refusal::NoStreet) => 'N',
        Err(Refusal::TooDeep) => 'F',
    }
}

#[test]
fn the_rule_answers_as_the_reference_on_every_cell_of_the_valley() {
    let mut compared = 0;
    for world in reference().worlds {
        let land = world.land();
        let known = |cell: &GridCell| land.get(cell).copied();
        for (wanted, answers) in &world.answers {
            let kind = match wanted.as_str() {
                "field" => Wanted::Field,
                "street" => Wanted::Street,
                slug => Wanted::Building(named(slug).unwrap()),
            };
            for (&(q, r), expected) in world.asked.iter().zip(answers.chars()).filter(|(_, answer)| *answer != '?') {
                let answer = place(&GridCell { q, r }, kind, world.rank, &known);
                // A camp leaves the domain only to found one, which is not decided here.
                if wanted == "campement" && answer == Err(Refusal::Outside) {
                    continue;
                }
                let answer = letter(answer);
                assert_eq!(answer, expected, "{}: {wanted} on ({q},{r})", world.name);
                compared += 1;
            }
        }
        // The reference says nothing of what stands outside the domain.
        let mut isolated: Vec<_> = land
            .iter()
            .filter(|(_, land)| land.owner == Owner::Us)
            .filter(|(cell, land)| land.built.is_some_and(|kind| is_isolated(cell, kind, &known)))
            .map(|(cell, _)| (cell.q, cell.r))
            .collect();
        let mut expected = world.isolated;
        isolated.sort();
        expected.sort();
        assert_eq!(isolated, expected, "{}", world.name);
    }
    assert!(compared > 250_000, "{compared}");
}

#[test]
fn the_market_costs_as_in_the_reference() {
    for Market { cells, lost, way: color } in reference().market {
        assert!((lost_on_the_way(cells) - lost).abs() < 1e-12);
        assert_eq!(format!("{:?}", way(lost)).to_lowercase(), color);
    }
}

#[test]
fn a_refusal_is_said_as_in_the_reference() {
    let said = reference().phrases;
    assert_eq!(Refusal::OtherDomain.phrase("Valmont"), said["OtherDomain"]);
    assert_eq!(Refusal::Rank(Rank::Village).phrase(""), said["Rank"]);
    assert_eq!(Refusal::Ground(Ground::Shore).phrase(""), said["Ground"]);
    assert_eq!(Refusal::TooDeep.phrase(""), said["TooDeep"]);
}

fn bare(biome: BiomeTypeEnum) -> Land {
    Land { biome, owner: Owner::Us, built: None, field: false, street: false }
}

const AT: GridCell = GridCell { q: 0, r: 0 };

#[test]
fn a_quay_stands_on_either_side_of_the_shore() {
    let quay = Wanted::Building(BuildingTypeEnum::QuaiPeche);
    // West of q = 0 is the sea, and a street goes along q = 1.
    let shore = |cell: &GridCell| {
        let biome = if cell.q < 0 { BiomeTypeEnum::Ocean } else { BiomeTypeEnum::Grassland };
        Some(Land { street: cell.q == 1, ..bare(biome) })
    };
    let wet = |cell: &GridCell| {
        let biome = if cell.q < 1 { BiomeTypeEnum::Ocean } else { BiomeTypeEnum::Grassland };
        Some(Land { street: cell.q == 1, ..bare(biome) })
    };
    assert_eq!(place(&AT, quay, Rank::Hamlet, &shore), Ok(()));
    assert_eq!(place(&AT, quay, Rank::Hamlet, &wet), Ok(()));
    let open = GridCell { q: -1, r: 0 };
    assert_eq!(place(&open, quay, Rank::Hamlet, &wet), Err(Refusal::Water));
    assert_eq!(place(&GridCell { q: 1, r: 0 }, quay, Rank::Hamlet, &shore), Err(Refusal::Ground(Ground::Shore)));
    let forge = Wanted::Building(BuildingTypeEnum::Forge);
    assert_eq!(place(&AT, forge, Rank::Hamlet, &wet), Err(Refusal::Water));
}

#[test]
fn what_is_not_seen_is_neither_allowed_nor_refused() {
    let forge = Wanted::Building(BuildingTypeEnum::Forge);
    let alone = |cell: &GridCell| (*cell == AT).then(|| bare(BiomeTypeEnum::Grassland));
    assert_eq!(place(&AT, forge, Rank::Hamlet, &alone), Err(Refusal::Unknown));
    assert_eq!(place(&GridCell { q: 5, r: 0 }, forge, Rank::Hamlet, &alone), Err(Refusal::Unknown));
    // A street in sight is enough.
    let street = |cell: &GridCell| match (cell.q, cell.r) {
        (0, 0) => Some(bare(BiomeTypeEnum::Grassland)),
        (0, 1) => Some(Land { street: true, ..bare(BiomeTypeEnum::Grassland) }),
        _ => None,
    };
    assert_eq!(place(&AT, forge, Rank::Hamlet, &street), Ok(()));
}

#[test]
fn a_street_starts_from_a_street_or_the_camp_and_stops_at_a_neighbour() {
    let line = |r: std::ops::Range<i32>| r.map(|r| GridCell { q: 0, r }).collect::<Vec<_>>();
    let land = |cell: &GridCell| {
        let mut land = bare(BiomeTypeEnum::Grassland);
        land.built = (*cell == AT).then_some(BuildingTypeEnum::Campement);
        land.owner = match cell.r {
            ..3 => Owner::Us,
            3..6 => Owner::Nobody,
            _ => Owner::Another,
        };
        Some(land)
    };
    assert_eq!(lay(&line(1..5), &land), Ok(()));
    let mut back = line(1..5);
    back.reverse();
    assert_eq!(lay(&back, &land), Ok(()));
    assert_eq!(lay(&line(2..5), &land), Err((GridCell { q: 0, r: 2 }, Refusal::NoStreet)));
    assert_eq!(lay(&line(1..7), &land), Err((GridCell { q: 0, r: 6 }, Refusal::OtherDomain)));
}

#[test]
fn erasing_a_street_tells_what_it_cuts_off() {
    let at = |r| GridCell { q: 0, r };
    // A street of five cells along q = 0, houses on both sides of its end and one behind the other.
    let streets: Vec<_> = (0..4).map(|r| [at(r), at(r + 1)]).collect();
    let built = |cell: &GridCell| match (cell.q, cell.r) {
        (1, 0) | (1, 4) | (2, 4) => Some(BuildingTypeEnum::HuttePalierI),
        (-1, 5) => Some(BuildingTypeEnum::Forge),
        _ => None,
    };
    let land = |cell: &GridCell| {
        let street = cell.q == 0 && (0..5).contains(&cell.r);
        Some(Land { built: built(cell), street, ..bare(BiomeTypeEnum::Grassland) })
    };
    let cells = [(1, 0), (1, 4), (2, 4), (-1, 5)].map(|(q, r)| GridCell { q, r });
    let buildings = || cells.iter().map(|cell| (*cell, built(cell).unwrap()));
    let way = along(&streets, at(4), at(2)).unwrap();
    assert_eq!(way, [at(4), at(3), at(2)]);
    assert_eq!(cut_off(buildings(), &streets, &way, &land), cells[1..]);
    // Cut in two, it still goes through every cell.
    assert_eq!(cut_off(buildings(), &streets, &[at(2), at(3)], &land), []);
    assert_eq!(along(&streets, at(0), at(7)), None);
    assert_eq!(along(&streets, at(1), at(1)), None);
}

#[test]
fn what_a_parcel_asks_and_the_days_told_are_those_of_the_reference() {
    // `besoins` and `annonce` of territoire.py.
    let expected = [
        [60.0, 7.0, 10.0], [160.0, 18.0, 14.0], [400.0, 44.0, 18.0], [900.0, 100.0, 24.0],
        [1900.0, 200.0, 30.0], [3230.0, 340.0, 34.0], [5491.0, 578.0, 40.0], [9335.0, 983.0, 46.0],
    ];
    for (held, [people, dwellings, days]) in (1..).zip(expected) {
        assert_eq!(needs(held), Stage { people, dwellings, days });
    }
    for (level, helpers, days) in
        [(0.0, 0, [4.7, 15.6]), (6.0, 3, [2.4, 7.6]), (12.0, 8, [1.4, 4.0]), (5.5, 1, [3.0, 9.6])]
    {
        assert_eq!(guess(level, helpers), days);
    }
    assert_eq!(rations(6.0, 3), 31.0);
    assert_eq!((rations_back(31.0, 30.0), rations_back(31.0, 4.0)), (15.5, 4.0));
}

#[test]
fn what_is_missing_is_told_in_words() {
    let needed = needs(1);
    let has = |people, dwellings, days| Stage { people, dwellings, days };
    assert_eq!(has(60.0, 9.0, 10.0).lacks(&needed), None);
    assert!(has(60.0, 9.0, 10.0).covers(&needed));
    let told = has(59.0, 4.0, 2.0).lacks(&needed).unwrap();
    assert_eq!(told, "Il manque encore 1 habitant, 3 logis et 8 jours");
    assert_eq!(has(70.0, 7.0, 9.0).lacks(&needed).unwrap(), "Il manque encore 1 jour");
}

/// Made by `tests/data/ranks.py` with the reference.
#[derive(Deserialize)]
struct Ranks {
    ranks: Vec<Asks>,
    hours: Vec<f64>,
    states: Vec<Weeks>,
}

#[derive(Deserialize)]
struct Asks {
    rank: Rank,
    people: u32,
    built: Vec<String>,
    /// Nothing at the last rank.
    missing: Option<Vec<(String, u32, u32)>>,
}

#[derive(Deserialize)]
struct Weeks {
    paid: Vec<bool>,
    condition: Vec<f64>,
    contestable: Vec<bool>,
}

fn ranks() -> Ranks {
    serde_json::from_str(include_str!("../../tests/data/ranks.json")).unwrap()
}

#[test]
fn a_rank_asks_for_what_the_reference_says() {
    for one in ranks().ranks {
        let built = one.built.iter().map(|slug| named(slug).unwrap()).collect();
        let missing = one.rank.next().map(|next| {
            let all = conditions(next, one.people, &built);
            let name = |what| match what {
                Asked::People => "people".to_string(),
                Asked::Building(kind) => settings::slug(kind),
                Asked::Workshops => "workshops".to_string(),
            };
            all.iter().filter(|one| !one.is_met()).map(|one| (name(one.what), one.has, one.needs)).collect::<Vec<_>>()
        });
        assert_eq!(missing, one.missing);
    }
}

#[test]
fn a_parcel_goes_bad_and_gets_better_as_in_the_reference() {
    const WEEK: f64 = 7.0 * 86400.0;
    let reference = ranks();
    for (steps, hours) in (0..).zip(reference.hours) {
        assert!((hours_a_week(steps) - hours).abs() < 1e-9);
    }
    for weeks in reference.states {
        let mut keep = Keep { condition: 100.0, at: 0.0, until: 0.0 };
        for (week, paid) in weeks.paid.iter().enumerate() {
            let start = week as f64 * WEEK;
            if *paid {
                keep.guard(start, WEEK, hours_a_week(2), 2);
            }
            keep.pass(start + WEEK, WEEK);
            assert!((keep.condition - weeks.condition[week]).abs() < 1e-6, "{keep:?}");
            assert_eq!(is_contestable(keep.condition), weeks.contestable[week]);
        }
    }
    // The first parcel never asks for anything.
    assert!(!Keep { condition: 100.0, at: 0.0, until: 0.0 }.is_due(WEEK, WEEK, 0));
    // Half a week ahead, and no hour is lost.
    let mut keep = Keep { condition: 50.0, at: 0.0, until: 0.0 };
    assert!(keep.is_due(0.0, WEEK, 1));
    keep.guard(0.0, WEEK, 6.0, 1);
    assert!(!keep.is_due(0.4 * WEEK, WEEK, 1) && keep.is_due(0.6 * WEEK, WEEK, 1));
    keep.guard(0.6 * WEEK, WEEK, 3.0, 1);
    assert!((keep.until - 1.5 * WEEK).abs() < 1.0);
}

#[test]
fn a_rank_comes_with_time_and_goes_with_time() {
    const DAY: f64 = 86400.0;
    let built = ["placeMarche", "lieuDeCulte", "forge", "tannerie"].map(|slug| named(slug).unwrap()).into();
    let mut climb = Climb { rank: Rank::Hamlet, ready_since: None, short_since: None };
    climb.pass(0.0, DAY, 200, &built);
    climb.pass(13.9 * DAY, DAY, 200, &built);
    assert_eq!((climb.rank, climb.rises_at(DAY)), (Rank::Hamlet, Some(14.0 * DAY)));
    // One leaves: all is to be held again.
    climb.pass(13.95 * DAY, DAY, 199, &built);
    climb.pass(14.0 * DAY, DAY, 200, &built);
    assert_eq!(climb.rises_at(DAY), Some(28.0 * DAY));
    climb.pass(28.0 * DAY, DAY, 200, &built);
    assert_eq!(climb, Climb { rank: Rank::Village, ready_since: None, short_since: None });
    // Without its buildings it stays, and with four people out of five too.
    climb.pass(30.0 * DAY, DAY, 160, &Default::default());
    assert_eq!(climb.falls_at(DAY), None);
    climb.pass(31.0 * DAY, DAY, 159, &built);
    climb.pass(60.9 * DAY, DAY, 159, &built);
    assert_eq!(climb.rank, Rank::Village);
    climb.pass(61.0 * DAY, DAY, 159, &built);
    assert_eq!(climb.rank, Rank::Hamlet);
    // Nothing is under a hamlet.
    climb.pass(200.0 * DAY, DAY, 0, &built);
    assert_eq!((climb.rank, climb.falls_at(DAY)), (Rank::Hamlet, None));
}
