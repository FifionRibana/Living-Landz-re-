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
    pub repair: RepairRule,
    pub buildings: Buildings,
    /// How fast goods go bad, by the kind of place.
    pub storage: HashMap<String, Storage>,
    pub season_spoil: SeasonSpoil,
    pub freshness: Freshness,
    pub stack: Stack,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Storage {
    Any(f64),
    /// By group of goods, or "default".
    ByGroup(HashMap<String, f64>),
}

/// How fast goods go bad, under each temperature in °C.
#[derive(Debug, Deserialize)]
pub struct SeasonSpoil {
    pub below_0: f64,
    pub below_8: f64,
    pub below_18: f64,
    pub above: f64,
}

#[derive(Debug, Deserialize)]
pub struct Freshness {
    /// Under it, food is worth less.
    pub stale_below: f64,
    pub stale_food_value: f64,
    /// The share of what is rotten that makes manure.
    pub to_manure_share: f64,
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

#[derive(Debug, Deserialize)]
pub struct RepairRule {
    /// The condition under which an object is repaired, unless the player says otherwise.
    pub auto_below: f64,
    /// A craftsman repairs what is this many levels above what they can make.
    pub threshold_ease: f64,
    /// Shares of a new one, for an object with nothing left.
    pub time_share: f64,
    pub material_share: f64,
    /// Points of the best condition lost by a repair at half of it.
    pub max_lost: f64,
    pub max_lost_master: f64,
    /// Under this best condition, a new one is made.
    pub retire_below: f64,
    /// Levels above the threshold that make a master.
    pub master_margin: f64,
    /// Share of the materials saved from an object made again.
    pub scrap_share: f64,
}

#[derive(Debug, Deserialize)]
pub struct Buildings {
    /// Points lost a day, by the name of the material.
    pub wall_per_day: HashMap<String, f64>,
    pub roof_per_day: HashMap<String, f64>,
    pub empty_factor: f64,
    pub winter_factor: f64,
    pub storm_points: f64,
    pub repair_material_share: f64,
    pub repair_time_share: f64,
    pub auto_below: f64,
    /// From the best to the worst.
    pub levels: Vec<BuildingLevel>,
    pub ruin_days_per_piece: f64,
}

/// What a building is worth from some condition on.
#[derive(Debug, Deserialize)]
pub struct BuildingLevel {
    pub from: f64,
    pub slug: String,
    pub name_fr: String,
    /// Factors of the work done there and of the comfort of those who live there.
    pub speed: f64,
    pub comfort: f64,
    /// How fast goods go bad there.
    pub spoil: f64,
}
