use super::{CropParams, FARMING};

/// What the soil is worth goes from 0 to 100, 70 being the norm. It comes back by itself, faster
/// at rest, but not beyond some point.
pub fn restore(fertility: f64, resting: bool, days: f64) -> f64 {
    let per_day = if resting { FARMING.fertility_rest_per_day } else { FARMING.fertility_per_day };
    let missing = (FARMING.fertility_rest_max - fertility).max(0.0);
    (fertility + (per_day * days).min(missing)).clamp(0.0, 100.0)
}

/// Only manure goes beyond that point.
pub fn spread_manure(fertility: f64, doses: f64) -> f64 {
    (fertility + doses * FARMING.manure).clamp(0.0, 100.0)
}

/// What a harvest leaves of it.
pub fn after_harvest(fertility: f64, crop: &CropParams) -> f64 {
    (fertility - crop.soil_cost).clamp(5.0, 100.0)
}

/// What it multiplies: 1 at 70.
pub fn fertility_effect(fertility: f64) -> f64 {
    (0.35 + 0.0093 * fertility).clamp(0.35, 1.2)
}
