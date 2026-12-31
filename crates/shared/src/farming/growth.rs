use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::{CropParams, CropWater, FARMING, OrchardParams, fertility_effect};

/// The water of a land where nothing tells it, from 0, dry, to 1, flooded.
pub const ORDINARY_WATER: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Encode, Decode, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Ploughed,
    Sown,
    Sprout,
    Green,
    Flower,
    Ripe,
}

/// `growth` goes from 0 to 1.
pub fn stage(growth: f64) -> Stage {
    let started = FARMING.stages.iter().rev().find(|(_, from)| growth >= from - 1e-9);
    started.map_or(Stage::Ploughed, |&(stage, _)| stage)
}

/// 0 under the least a plant asks for, 1 at its best temperature, a little less above.
fn warmth(crop: &CropParams, temperature: f64) -> f64 {
    let (min, best) = (crop.temp_min, crop.temp_best);
    match temperature {
        t if t <= min => 0.0,
        t if t <= best => (t - min) / (best - min),
        t => (1.0 - (t - best) / 18.0).max(0.35),
    }
}

fn watering(crop: &CropParams, water: f64) -> f64 {
    let ideal = match crop.water {
        CropWater::Any => 0.5,
        CropWater::Likes => 0.62,
        CropWater::Dry => 0.35,
        CropWater::Flooded => 0.95,
    };
    (1.15 - 1.5 * (water - ideal).abs()).clamp(0.3, 1.0)
}

/// What a crop grows in a day of this temperature, from 0 to 1, or nothing when frost kills it.
pub fn growth_per_day(crop: &CropParams, temperature: f64, water: f64) -> Option<f64> {
    let grown = warmth(crop, temperature) * (0.4 + 0.6 * watering(crop, water));
    (temperature >= crop.frost_kills_below).then_some(grown / FARMING.growth_days)
}

/// 1 for a farmer of level 9.
pub fn knowledge_effect(level: f64) -> f64 {
    0.55 + 0.05 * level
}

/// The kilos a cell gives. `care` is the part of the upkeep really done, `waited` the days spent
/// ripe.
pub fn harvest(crop: &CropParams, fertility: f64, level: f64, care: f64, waited: f64) -> f64 {
    let lost = (waited - FARMING.spoil_after_days) * FARMING.spoil_per_day;
    let full = crop.kilos * fertility_effect(fertility) * knowledge_effect(level);
    (full * (0.5 + 0.5 * care) * (1.0 - lost.clamp(0.0, 1.0))).round_ties_even()
}

/// The kilos an orchard gives in a week of a month, from 1 to 12. `frozen`: it froze while the
/// trees were in flower, so there is no fruit this year.
pub fn picking(orchard: &OrchardParams, month: u32, age_days: f64, level: f64, frozen: bool) -> f64 {
    let (first, full) = (FARMING.orchard_first_days, FARMING.orchard_full_days);
    if !orchard.months.contains(&month) || frozen || age_days < first {
        return 0.0;
    }
    let grown = (0.4 + 0.6 * (age_days - first) / (full - first)).clamp(0.4, 1.0);
    (orchard.kilos * knowledge_effect(level) * grown).round_ties_even()
}

/// How much longer the work is, `distance` cells away from the farm. The yield does not change.
pub fn remoteness(distance: u32) -> f64 {
    1.0 + FARMING.travel_per_cell * f64::from(distance.saturating_sub(1))
}

/// How long the work of a farmer of level 7 takes.
fn hours(work: f64, level: f64, distance: u32) -> f64 {
    work * remoteness(distance) / (0.6 + 0.06 * level)
}

/// The hours of a whole cycle.
pub fn work_hours(crop: &CropParams, level: f64, distance: u32) -> f64 {
    hours(crop.work_h, level, distance)
}

/// The hours to plant a cell of an orchard, and as much for each week of picking.
pub fn planting_hours(level: f64, distance: u32) -> f64 {
    hours(FARMING.orchard_h, level, distance)
}

/// Whether a field is worth its way from the farm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Near,
    Far,
    /// Possible, seldom worth it.
    Remote,
}

pub fn reach(distance: u32) -> Reach {
    match distance {
        d if d <= FARMING.farm_near => Reach::Near,
        d if d <= FARMING.farm_far => Reach::Far,
        _ => Reach::Remote,
    }
}
