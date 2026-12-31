use super::{Character, Condition};
use super::settings::*;
use crate::goods::effect;

/// By the quality of the tool as it is felt, from 0 to 100, or for bare hands.
pub fn tool_factor(tool: Option<f64>) -> f64 {
    tool.map_or(NO_TOOL, effect)
}

/// 1 = a craftsman of level 7, content and rested, with an ordinary tool.
pub fn work_speed(level: f64, tool: Option<f64>, condition: &Condition) -> f64 {
    ((0.6 + 0.06 * level) * tool_factor(tool) * condition.speed()).max(SLOWEST)
}

/// The speed of someone, with their traits. `team`: with others; `teaches`: has an apprentice.
pub fn speed_at_work(
    level: f64,
    tool: Option<f64>,
    condition: &Condition,
    character: Character,
    team: bool,
    teaches: bool,
) -> f64 {
    let teaching = if teaches { TEACHING_SPEED } else { 1.0 };
    (work_speed(level, tool, condition) * teaching * character.work_speed(team)).max(SLOWEST)
}
