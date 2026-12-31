use super::{BuildingLevel, Storage, WEAR, building_level, temperature};
use crate::BuildingTypeEnum;

/// Where goods are when no building takes them.
const GROUND: &str = "ground";

/// The kind of place a building is for the goods, by its name in the settings.
fn storage(kind: BuildingTypeEnum) -> Option<&'static str> {
    match kind {
        BuildingTypeEnum::Glaciere => Some("ice_house"),
        BuildingTypeEnum::GrenierSilo => Some("granary"),
        BuildingTypeEnum::Entrepot | BuildingTypeEnum::EntrepotComptoir => Some("warehouse"),
        _ => None,
    }
}

/// How fast goods go bad at a place, next to a good warehouse. `group` is that of
/// `resources.items.keeps_as`.
pub fn place_factor(place: &str, group: Option<&str>) -> f64 {
    match &WEAR.storage[place] {
        Storage::Any(factor) => *factor,
        Storage::ByGroup(groups) => {
            group.and_then(|group| groups.get(group)).copied().unwrap_or(groups["default"])
        }
    }
}

/// The same at the best place there is: outside, or one of these buildings, each with its
/// condition.
pub fn best_place(buildings: &[(BuildingTypeEnum, f64)], group: Option<&str>) -> f64 {
    let inside = buildings.iter().filter_map(|&(kind, condition)| {
        let BuildingLevel { spoil, .. } = building_level(condition);
        Some(place_factor(storage(kind)?, group) * spoil)
    });
    inside.fold(place_factor(GROUND, group), f64::min)
}

/// How fast goods go bad at a temperature, in °C.
pub fn season_factor(temperature: f64) -> f64 {
    let season = &WEAR.season_spoil;
    match temperature {
        t if t < 0.0 => season.below_0,
        t if t < 8.0 => season.below_8,
        t if t < 18.0 => season.below_18,
        _ => season.above,
    }
}

/// The last `days`, each counted as fast as its season, where the mean of the year is `mean` °C.
/// `today` is the day of the year.
pub fn seasoned_days(mean: f64, today: f64, days: f64) -> f64 {
    let (mut sum, mut left) = (0.0, days);
    while left > 0.0 {
        // The season does not change within a day.
        sum += left.min(1.0) * season_factor(temperature(mean, today - (days - left)));
        left -= 1.0;
    }
    sum
}

/// The freshness of goods that lose the part `per_day` of it a day, after some time.
/// `place` comes from `best_place`, `days` from `seasoned_days`.
pub fn keep(freshness: f64, per_day: f64, place: f64, days: f64) -> f64 {
    (freshness - 100.0 * per_day * days * place).max(0.0)
}

/// The days before such goods are rotten, if nothing changes but the seasons: a year at most.
pub fn days_left(freshness: f64, per_day: f64, place: f64, mean: f64, today: f64) -> f64 {
    let mut left = freshness;
    for day in 0..365 {
        let lost = 100.0 * per_day * place * season_factor(temperature(mean, today + f64::from(day)));
        if left <= lost {
            return f64::from(day) + left / lost;
        }
        left -= lost;
    }
    365.0
}

/// The share of its food that an item of this freshness still gives.
pub fn nourishes(freshness: f64) -> f64 {
    let rule = &WEAR.freshness;
    match freshness {
        f if f >= rule.stale_below => 1.0,
        f if f > 0.0 => rule.stale_food_value,
        _ => 0.0,
    }
}

/// The manure that so many rotten items make. `chance`, from 0 to 1, decides for the last one.
pub fn manure(rotten: i32, chance: f64) -> i32 {
    (f64::from(rotten) * WEAR.freshness.to_manure_share + chance).floor() as i32
}
