use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

const FILE: &str = include_str!("../../../../assets/data/usure.json");

/// Every setting of quality and wear, from `assets/data/usure.json`. No other number may lie
/// about elsewhere.
pub static WEAR: LazyLock<Settings> = LazyLock::new(|| serde_json::from_str(FILE).unwrap());

#[derive(Debug, Deserialize)]
pub struct Settings {
    pub quality: Quality,
    /// In the order of `Pace`.
    pub pace: Vec<PaceRule>,
    pub effect: Effect,
    /// By class of object, as in `resources.items.wear_class`.
    pub wear: HashMap<String, Wear>,
    pub wear_quality: Span,
    pub material_wear: HashMap<String, f64>,
    pub stack: Stack,
}

/// How far apart two piles may be and still be put together.
#[derive(Debug, Deserialize)]
pub struct Stack {
    pub quality_gap: f64,
    pub freshness_gap: f64,
}

/// What weighs on the quality of something made.
#[derive(Debug, Deserialize)]
pub struct Quality {
    pub skill: f64,
    pub skill_at_threshold: f64,
    pub per_level: f64,
    pub material: f64,
    pub tool: f64,
    pub workshop: f64,
    /// Points that chance adds or takes, at most.
    pub spread: f64,
    pub masterwork_from: f64,
    pub masterwork_chance: f64,
    pub masterwork_bonus: f64,
}

#[derive(Debug, Deserialize)]
pub struct PaceRule {
    pub slug: String,
    /// Factor of the time it takes.
    pub time: f64,
    pub quality: f64,
}

/// What an object multiplies, according to its quality.
#[derive(Debug, Deserialize)]
pub struct Effect {
    pub at_0: f64,
    pub at_100: f64,
    pub norm: f64,
    /// Below this condition, the quality is felt less and less, down to a share of it.
    pub worn_below: f64,
    pub worn_floor: f64,
}

#[derive(Debug, Deserialize)]
pub struct Wear {
    /// Points of condition lost at each use.
    pub points: f64,
}

/// A factor that goes from one value to the other with the quality.
#[derive(Debug, Deserialize)]
pub struct Span {
    pub at_0: f64,
    pub at_100: f64,
}
