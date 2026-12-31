use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{BuildingLevel, WEAR};
use crate::kit::{Roof, Wall};

/// The year goes this far around its mean temperature, in °C, from its coldest day.
const SEASONS: f64 = 9.0;
const COLDEST_DAY: f64 = 19.0;
/// Under this temperature, the winter wears out the buildings.
const WINTER: f64 = 5.0;
/// However often it was repaired, an object can be brought back to this condition.
const LOWEST_MAX: f64 = 20.0;

/// Points a repair gives back at least.
const LEAST_GAIN: f64 = 10.0;

/// What a repair gives, and what it costs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Repair {
    /// The new condition, which is also the best one from now on.
    pub condition: f64,
    /// Shares of the time and of the materials of a new one.
    pub time: f64,
    pub material: f64,
}

/// Repair an object whose making asks for the level `threshold`. Nothing when it is as good as it
/// can be, or when the craftsman is not good enough.
pub fn repair(condition: f64, max: f64, level: f64, threshold: f64) -> Option<Repair> {
    let rule = &WEAR.repair;
    if level < (threshold - rule.threshold_ease).max(0.0) || condition >= max {
        return None;
    }
    let master = level >= threshold + rule.master_margin;
    let lost = if master { rule.max_lost_master } else { rule.max_lost };
    let missing = (max - condition) / 100.0;
    Some(Repair {
        condition: (max - lost * missing / 0.5).max(LOWEST_MAX),
        time: rule.time_share * missing,
        material: rule.material_share * missing,
    })
}

/// Whether it is time to repair an object, when the player wants it done under this condition.
/// One that was often repaired waits a little more: it would gain nothing.
pub fn needs_repair(condition: f64, max: f64, below: f64) -> bool {
    condition < below.min(max - LEAST_GAIN)
}

/// Rather than repair an object that was repaired too often, a craftsman able to make a new one
/// does it, with what can be saved of the old one.
pub fn is_remade(max: f64, level: f64, threshold: f64) -> bool {
    max < WEAR.repair.retire_below && level >= threshold
}

/// The condition of a building after some days.
pub fn weather(
    condition: f64,
    (wall, roof): (Wall, Roof),
    days: f64,
    lived_in: bool,
    winter: bool,
    storms: u32,
) -> f64 {
    let rule = &WEAR.buildings;
    let per_day = rule.wall_per_day[wall.piece()] * 0.4 + rule.roof_per_day[roof.piece()] * 0.6;
    let empty = if lived_in { 1.0 } else { rule.empty_factor };
    let cold = if winter { rule.winter_factor } else { 1.0 };
    let stormy = f64::from(storms) * rule.storm_points;
    (condition - per_day * days * empty * cold - stormy).max(0.0)
}

/// The temperature of a day, where the mean of the year is `mean` °C.
pub fn temperature(mean: f64, day_of_year: f64) -> f64 {
    mean - SEASONS * ((day_of_year - COLDEST_DAY) / 365.0 * TAU).cos()
}

/// The days between the clock and the season of the game, as the bits of a float: 0 but in dev
/// mode, to try a summer in winter.
static SEASON_SHIFT: AtomicU64 = AtomicU64::new(0);

/// The client takes that of the server.
pub fn season_shift() -> f64 {
    f64::from_bits(SEASON_SHIFT.load(Ordering::Relaxed))
}

pub fn shift_season(days: f64) {
    SEASON_SHIFT.store(days.to_bits(), Ordering::Relaxed);
}

/// From the clock, in the order of the seasons. 0 is the start of January 1st.
pub fn day_of_year() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    (now.as_secs_f64() / 86_400.0 + season_shift()).rem_euclid(365.2425)
}

/// Whether it is cold enough to wear out the buildings.
pub fn is_winter(mean: f64, day_of_year: f64) -> bool {
    temperature(mean, day_of_year) < WINTER
}

/// One of the four states of a building, from its condition.
pub fn building_level(condition: f64) -> &'static BuildingLevel {
    let levels = &WEAR.buildings.levels;
    levels.iter().find(|level| condition >= level.from).unwrap_or(&levels[levels.len() - 1])
}

/// The pieces a building has lost since it is closed.
pub fn ruin(days_closed: f64) -> u32 {
    (days_closed / WEAR.buildings.ruin_days_per_piece) as u32
}

/// Take a part of a good counted in whole ones: how many to begin, and what is left of the last
/// one begun. `started` is what was left before.
pub fn draw(started: f64, needed: f64) -> (i32, f64) {
    let whole = (needed - started - 1e-9).ceil().max(0.0);
    (whole as i32, (started + whole - needed).max(0.0))
}
