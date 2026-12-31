//! Where a plant may be grown, and what it would give there. The client foretells with it, the
//! server decides with it.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use bevy::math::Vec2;
use hexx::HexLayout;

use super::{Climate, FARMING, Plant, growth_per_day, harvest, planting_hours, starting_fertility, work_hours};
use crate::goods::temperature;
use crate::grid::GridCell;
use crate::ground::{chance, to_ground};
use crate::{BiomeTypeEnum, StreetData};

/// Cells that one gesture may paint.
pub const MAX_PAINTED: usize = 200;

const DAYS: f64 = 365.0;

/// What a cell is now.
#[derive(Debug, Clone, Copy)]
pub struct Land {
    pub biome: BiomeTypeEnum,
    /// Temperature of the year, in °C.
    pub mean: f64,
    /// Something stands there, a site included.
    pub built: bool,
    pub field: bool,
    /// A street goes through its centre.
    pub street: bool,
}

/// Why nothing can be grown on a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Refusal {
    Built,
    /// Water, ice, or a land nobody has seen.
    Barren,
    TooCold,
    /// For a fruit tree.
    TooHot,
    NoFarm,
    NoRoad,
    /// From the road, through the other fields.
    TooFar,
}

/// For each cell of a gesture, its distance to the nearest farm, or what forbids it.
pub fn survey(
    cells: &[GridCell],
    plant: Plant,
    farms: &[GridCell],
    land: impl Fn(&GridCell) -> Option<Land>,
) -> Vec<Result<u32, Refusal>> {
    // Whole chunks have the same climate.
    let mut suits: HashMap<u64, Result<(), Refusal>> = HashMap::new();
    let mut alone = |cell: &GridCell| {
        let land = land(cell).ok_or(Refusal::Barren)?;
        if land.built {
            return Err(Refusal::Built);
        }
        starting_fertility(land.biome).ok_or(Refusal::Barren)?;
        (*suits.entry(land.mean.to_bits()).or_insert_with(|| suits_climate(plant, land.mean)))?;
        let far = |farm: &GridCell| farm.to_hex().unsigned_distance_to(cell.to_hex());
        farms.iter().map(far).min().ok_or(Refusal::NoFarm)
    };
    let mut found: Vec<_> = cells.iter().map(&mut alone).collect();

    let kept = cells.iter().zip(&found).filter(|(_, found)| found.is_ok()).map(|(cell, _)| *cell);
    let roads = roads(kept.collect(), &land);
    for (cell, found) in cells.iter().zip(&mut found) {
        if found.is_ok() {
            *found = match roads.get(cell) {
                None => Err(Refusal::NoRoad),
                Some(&steps) if steps > FARMING.road_depth => Err(Refusal::TooFar),
                _ => *found,
            };
        }
    }
    found
}

/// How many cells from a street each field is, old or new: 1 beside it. Fields give way to one
/// another; those that no street reaches are not there.
fn roads(new: HashSet<GridCell>, land: &impl Fn(&GridCell) -> Option<Land>) -> HashMap<GridCell, u32> {
    let has_street = |cell: &GridCell| land(cell).is_some_and(|land| land.street);
    let mut fields = new.clone();
    let mut left: Vec<_> = new.into_iter().collect();
    while let Some(cell) = left.pop() {
        for next in cell.neighbors() {
            if !fields.contains(&next) && land(&next).is_some_and(|land| land.field) {
                fields.insert(next);
                left.push(next);
            }
        }
    }
    let mut steps = HashMap::new();
    let mut beside = VecDeque::new();
    for cell in &fields {
        if has_street(cell) {
            steps.insert(*cell, 0);
            beside.push_front(*cell);
        } else if cell.neighbors().iter().any(has_street) {
            steps.insert(*cell, 1);
            beside.push_back(*cell);
        }
    }
    while let Some(cell) = beside.pop_front() {
        for next in cell.neighbors() {
            if fields.contains(&next) && !steps.contains_key(&next) {
                steps.insert(next, steps[&cell] + 1);
                beside.push_back(next);
            }
        }
    }
    steps
}

/// Whether a plant can give anything where the mean of the year is `mean` °C.
pub fn suits_climate(plant: Plant, mean: f64) -> Result<(), Refusal> {
    match plant {
        Plant::Crop(_) => {
            let climate = Climate { mean, water: super::ORDINARY_WATER, today: 0.0, speed: 1.0 };
            days_to_harvest(plant, &climate).map(|_| ()).ok_or(Refusal::TooCold)
        }
        Plant::Orchard(orchard) if mean < orchard.params.temp_min => Err(Refusal::TooCold),
        Plant::Orchard(orchard) if mean > orchard.params.temp_max => Err(Refusal::TooHot),
        Plant::Orchard(_) => Ok(()),
    }
}

/// The days before a crop is ripe, sown today or after the last frost that would kill it. Nothing
/// when no year is long enough, nor for an orchard.
pub fn days_to_harvest(plant: Plant, climate: &Climate) -> Option<f64> {
    days_from(0.0, plant, climate)
}

/// The same for a crop that has already grown so much.
pub fn days_from(growth: f64, plant: Plant, climate: &Climate) -> Option<f64> {
    let Plant::Crop(crop) = plant else { return None };
    let (mut grown, mut day) = (growth, 0.0);
    while day < 2.0 * DAYS {
        // The seasons stay those of the calendar.
        let today = temperature(climate.mean, (climate.today + day).floor());
        match growth_per_day(&crop.params, today, climate.water).map(|per_day| per_day * climate.speed) {
            Some(per_day) if grown + per_day >= 1.0 => return Some(day + (1.0 - grown) / per_day),
            Some(per_day) => grown += per_day,
            None => grown = 0.0,
        }
        day += 1.0;
    }
    None
}

/// What fields would give and ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Forecast {
    /// Of a harvest, or of a week of picking once the trees are full-grown.
    pub kilos: f64,
    /// In a week, when the plant grows at its fastest, or is picked.
    pub hours: f64,
    /// Before the first harvest of a crop.
    pub days: Option<f64>,
}

/// `plots`: the fertility of each cell and its distance to the farm.
pub fn forecast(plant: Plant, plots: &[(f64, u32)], level: f64, climate: &Climate) -> Forecast {
    let total = |of: &dyn Fn(f64, u32) -> f64| plots.iter().map(|&(soil, distance)| of(soil, distance)).sum();
    match plant {
        Plant::Crop(crop) => {
            let per_day = |day| growth_per_day(&crop.params, temperature(climate.mean, day), climate.water);
            let fastest = (0..DAYS as u32).filter_map(|day| per_day(day.into())).fold(0.0, f64::max);
            Forecast {
                kilos: total(&|soil, _| harvest(&crop.params, soil, level, 1.0, 0.0)),
                hours: total(&|_, distance| work_hours(&crop.params, level, distance)) * fastest * 7.0,
                days: days_to_harvest(plant, climate),
            }
        }
        Plant::Orchard(orchard) => {
            let month = orchard.params.months[0];
            let full = FARMING.orchard_full_days;
            Forecast {
                kilos: total(&|_, _| super::picking(&orchard.params, month, full, level, false)),
                hours: total(&|_, distance| planting_hours(level, distance)),
                days: None,
            }
        }
    }
}

/// The direction of the rows, in whole degrees from 0 to 179, on the ground: one for all the
/// cells of a gesture that touch each other. It is that of a field beside of the same plant, or
/// else that of the nearest street. `beside` gives the angle of such a field.
pub fn row_angles(
    cells: &[GridCell],
    beside: impl Fn(&GridCell) -> Option<i16>,
    streets: &[StreetData],
    layout: &HexLayout,
) -> HashMap<GridCell, i16> {
    let mut left: BTreeSet<_> = (0..cells.len()).collect();
    let index: HashMap<_, _> = cells.iter().enumerate().map(|(i, cell)| (*cell, i)).collect();
    let mut angles = HashMap::new();
    while let Some(first) = left.pop_first() {
        let (mut group, mut seen) = (vec![cells[first]], 0);
        while seen < group.len() {
            for next in group[seen].neighbors() {
                if let Some(i) = index.get(&next)
                    && left.remove(i)
                {
                    group.push(next);
                }
            }
            seen += 1;
        }
        let near = group.iter().flat_map(GridCell::neighbors).filter(|cell| !index.contains_key(cell));
        let mut touched: HashMap<i16, usize> = HashMap::new();
        for angle in near.filter_map(|cell| beside(&cell)) {
            *touched.entry(angle).or_default() += 1;
        }
        // The one that touches the most, the same on every run.
        let most = touched.into_iter().max_by_key(|&(angle, count)| (count, angle)).map(|(angle, _)| angle);
        let angle = most.or_else(|| along_street(&group, streets, layout)).unwrap_or_else(|| {
            (chance(&[cells[first].q.into(), cells[first].r.into(), 71]) * 180.0) as i16 % 180
        });
        angles.extend(group.into_iter().map(|cell| (cell, angle)));
    }
    angles
}

/// The direction of the piece of street nearest to one of these cells.
fn along_street(group: &[GridCell], streets: &[StreetData], layout: &HexLayout) -> Option<i16> {
    let centers: Vec<Vec2> = group.iter().map(|cell| layout.hex_to_world_pos(cell.to_hex())).collect();
    let pieces = streets.iter().flat_map(|street| street.points.windows(2));
    let pieces = pieces.map(|ends| (Vec2::from(ends[0]), Vec2::from(ends[1]))).filter(|(a, b)| a != b);
    let away = |(a, b): &(Vec2, Vec2)| {
        let far = |center: &Vec2| to_ground((a + b) / 2.0 - center).length();
        centers.iter().map(far).fold(f32::MAX, f32::min)
    };
    let (a, b) = pieces.min_by(|one, other| away(one).total_cmp(&away(other)))?;
    let along = to_ground(b - a);
    Some((along.y.atan2(along.x).to_degrees().round() as i16).rem_euclid(180))
}

#[cfg(test)]
mod tests {
    use super::super::tests::catalogue;
    use super::*;
    use crate::constants::{HEX_RATIO, HEX_SIZE};

    const MEADOW: Land =
        Land { biome: BiomeTypeEnum::Grassland, mean: 10.0, built: false, field: false, street: false };

    fn at(q: i32) -> GridCell {
        GridCell { q, r: 0 }
    }

    #[test]
    fn a_field_needs_a_road_a_farm_and_free_land() {
        let farming = catalogue();
        let wheat = farming.plant(1).unwrap();
        // A line of cells: the street goes through 0, a house stands on 3.
        let land = |cell: &GridCell| {
            let built = *cell == at(3);
            (cell.q < 20).then_some(Land { built, street: *cell == at(0), ..MEADOW })
        };
        let line: Vec<_> = (0..5).map(at).collect();
        let found = survey(&line, wheat, &[at(-2)], land);
        use Refusal::*;
        assert_eq!(found, [Ok(2), Ok(3), Ok(4), Err(Built), Err(NoRoad)]);
        assert_eq!(survey(&line[..1], wheat, &[], land), [Err(NoFarm)]);
        // Without the house, the road serves five fields in a row.
        let open = |cell: &GridCell| land(cell).map(|land| Land { built: false, ..land });
        let line: Vec<_> = (0..8).map(at).collect();
        let found = survey(&line, wheat, &[at(-1)], open);
        assert_eq!(found[5..], [Ok(6), Err(TooFar), Err(TooFar)]);
        // Fields already there are a way too.
        let fields = |cell: &GridCell| open(cell).map(|land| Land { field: (1..5).contains(&cell.q) && cell.r == 0, ..land });
        assert_eq!(survey(&[at(5)], wheat, &[at(-1)], fields), [Ok(6)]);
        assert_eq!(survey(&[at(5)], wheat, &[at(-1)], open), [Err(NoRoad)]);
        assert_eq!(survey(&[at(25)], wheat, &[at(-1)], open), [Err(Barren)]);
    }

    #[test]
    fn each_plant_asks_for_its_climate() {
        let farming = catalogue();
        let id = |slug: &str| {
            let crops = farming.crops.iter().map(|one| (&one.slug, one.id));
            let (_, id) = crops.chain(farming.orchards.iter().map(|one| (&one.slug, one.id))).find(|(s, _)| *s == slug).unwrap();
            farming.plant(id).unwrap()
        };
        let suits = |slug: &str, mean| suits_climate(id(slug), mean);
        assert_eq!(suits("wheat", 10.0), Ok(()));
        assert_eq!(suits("wheat", -12.0), Err(Refusal::TooCold));
        assert_eq!(suits("rice", 2.0), Err(Refusal::TooCold));
        assert_eq!(suits("rye", 2.0), Ok(()));
        assert_eq!(suits("apple", 4.0), Err(Refusal::TooCold));
        assert_eq!(suits("apple", 25.0), Err(Refusal::TooHot));
    }

    #[test]
    fn the_forecast_is_what_a_field_gives() {
        let farming = catalogue();
        let wheat = farming.plant(1).unwrap();
        let Plant::Crop(crop) = wheat else { panic!() };
        let mut climate = Climate { mean: 10.0, water: super::super::ORDINARY_WATER, today: 180.0, speed: 1.0 };
        let told = forecast(wheat, &[(70.0, 1), (70.0, 2)], 9.0, &climate);
        assert_eq!(told.kilos, 2.0 * harvest(&crop.params, 70.0, 9.0, 1.0, 0.0));
        let cycle = work_hours(&crop.params, 9.0, 1) + work_hours(&crop.params, 9.0, 2);
        assert!((told.hours - cycle).abs() < 0.05 * cycle, "{told:?} {cycle}");
        assert!((7.0..10.0).contains(&told.days.unwrap()), "{told:?}");
        // Sown at the end of December: early April, as in the plan.
        climate.today = 364.0;
        assert!((90.0..100.0).contains(&days_to_harvest(wheat, &climate).unwrap()));
    }

    #[test]
    fn a_gesture_gives_one_angle_to_what_touches() {
        let layout = HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE);
        let center = |cell: GridCell| layout.hex_to_world_pos(cell.to_hex()).to_array();
        let cells = [at(0), at(1), at(9), at(2)];
        let street = StreetData {
            cells: [at(-3), at(-2)],
            points: vec![center(at(-3)), center(at(-2))],
            width: 11.0,
            paved: false,
        };
        let expected = to_ground(Vec2::from(center(at(-2))) - Vec2::from(center(at(-3))));
        let expected = (expected.y.atan2(expected.x).to_degrees().round() as i16).rem_euclid(180);
        let free = row_angles(&cells, |_| None, &[street.clone()], &layout);
        assert!(cells.iter().all(|cell| free[cell] == expected), "{free:?} {expected}");
        // The field beside the first group leads it, not the lone cell.
        let led = row_angles(&cells, |cell| (*cell == at(3)).then_some(33), &[street], &layout);
        assert_eq!([led[&at(0)], led[&at(1)], led[&at(2)], led[&at(9)]], [33, 33, 33, expected]);
        let wild = row_angles(&cells, |_| None, &[], &layout);
        assert!(wild.values().all(|angle| (0..180).contains(angle)));
    }
}
