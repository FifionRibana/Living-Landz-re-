use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::Diet;

pub(super) const FILE: &str = include_str!("../../../../tools/game_seed/data/betes.json");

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
    /// How many times too large they are drawn: a sheep would be three pixels.
    pub draw_scale: f32,
    /// Animals drawn in a herd, at most.
    pub max_drawn: usize,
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
    /// Only for those that hunt; the hunger of the others never changes.
    pub hunger_per_day: HashMap<String, f64>,
    /// The hunger from which it hunts, then goes near people, then does so under the moon of the
    /// wolves.
    pub hunt_from: f64,
    pub bold_from: f64,
    pub wolf_moon_bold_from: f64,
    /// How much better a hunt does in winter and in summer.
    pub wild_hunt_season: HuntSeason,
    /// The chance of an attack, by hunter, then by prey or by guard.
    pub attack: HashMap<String, HashMap<String, f64>>,
    pub people: PeopleSettings,
    pub winter: WinterSettings,
}

#[derive(Debug, Deserialize)]
pub struct HuntSeason {
    pub winter: f64,
    pub summer: f64,
}

#[derive(Debug, Deserialize)]
pub struct PeopleSettings {
    /// From this many together, people are left alone.
    pub safe_group: u32,
}

#[derive(Debug, Deserialize)]
pub struct WinterSettings {
    /// From 1 to 12: the months of winter.
    pub den_months: Vec<u32>,
    pub den_species: Vec<String>,
    /// How much worse the hunger is.
    pub hungry_factor: f64,
}

// Not in the file: the reference writes them in its formulas.

pub(super) const WOLF: &str = "wolf";
/// What the wolves live on.
pub(super) const PREY: [&str; 4] = ["redDeer", "reindeer", "antelope", "boar"];
/// Prey that a wolf kills in a day.
pub(super) const KILLS_PER_WOLF: f64 = 0.035;
/// What remains after a day where the land feeds none.
pub(super) const LEFT_WITHOUT_FOOD: f64 = 0.97;
/// What those that do not hunt always feel.
pub(super) const ORDINARY_HUNGER: f64 = 0.3;
pub(super) const SUMMER: std::ops::RangeInclusive<u32> = 5..=9;
/// How many cells a herd remembers.
pub const TRACE: usize = 12;
/// How many cells away a person sees a herd, by day and by night.
pub(super) const SIGHT: [i32; 2] = [7, 4];
/// How many cells away a hunter or a scout reads tracks.
pub(super) const TRACKS: i32 = 10;
/// The Perception of an ordinary person.
pub const ORDINARY_EYE: i32 = 11;
/// Hours from a hunt to the next one.
pub const HUNT_PAUSE_H: f64 = 4.0;
/// The part of the newcomers that settle.
pub(super) const SETTLE: f64 = 0.5;
