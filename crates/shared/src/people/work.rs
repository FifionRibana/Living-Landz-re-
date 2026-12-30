use super::{Character, Condition};
use super::settings::*;

/// `quality` from 0 to 100.
pub fn tool_factor(quality: f64) -> f64 {
    if quality < 50.0 {
        1.0 - 0.15 * (1.0 - quality / 50.0)
    } else {
        1.0 + 0.20 * (quality - 50.0) / 50.0
    }
}

/// 1 = a craftsman of level 7, content and rested, with an ordinary tool.
pub fn work_speed(level: f64, tool: f64, condition: &Condition) -> f64 {
    ((0.6 + 0.06 * level) * tool_factor(tool) * condition.speed()).max(SLOWEST)
}

/// From 0 to 100, or nothing when the level is below the threshold.
pub fn work_quality(
    level: f64,
    threshold: f64,
    material: f64,
    character: Character,
) -> Option<f64> {
    let made = 0.7 * (30.0 + 4.0 * (level - threshold)) + 0.3 * material + character.quality();
    (level >= threshold).then(|| made.clamp(5.0, 100.0))
}
