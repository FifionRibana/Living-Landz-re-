use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::Diet;

const FILE: &str = include_str!("../../../../tools/game_seed/data/betes.json");

/// The settings common to all the wild animals, from `betes.json`. Those of each one are in its
/// [`Species`](super::Species).
pub static WILDLIFE: LazyLock<Settings> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct File {
        settings: Settings,
    }
    serde_json::from_str::<File>(FILE).unwrap().settings
});

#[derive(Debug, Deserialize)]
pub struct Settings {
    /// The side of a zone, in cells.
    pub zone_cells: i32,
    /// How many of each species, by slug, a zone of a good biome feeds.
    pub capacity: HashMap<String, f64>,
    /// The part that is born in a day where there is room.
    pub growth_per_day: HashMap<Diet, f64>,
    /// The part of what the neighbours have more that comes in a day.
    pub recolonise_per_day: f64,
    /// Large animals that a wolf needs in its zone.
    pub prey_per_wolf: f64,
}

// Not in the file: the reference writes them in its formulas.

pub(super) const WOLF: &str = "wolf";
/// What the wolves live on.
pub(super) const PREY: [&str; 4] = ["redDeer", "reindeer", "antelope", "boar"];
/// Prey that a wolf kills in a day.
pub(super) const KILLS_PER_WOLF: f64 = 0.035;
/// What remains after a day where the land feeds none.
pub(super) const LEFT_WITHOUT_FOOD: f64 = 0.97;
/// The part of the newcomers that settle.
pub(super) const SETTLE: f64 = 0.5;
