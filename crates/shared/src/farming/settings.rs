use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::{Stage, Task};
use crate::BiomeTypeEnum;

const FILE: &str = include_str!("../../../../tools/game_seed/data/cultures.json");

/// The settings common to all the plants, from `cultures.json`. Those of each one are in the
/// [`Farming`](super::Farming) catalogue. No other number may lie about elsewhere.
pub static FARMING: LazyLock<Settings> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct File {
        settings: Settings,
    }
    serde_json::from_str::<File>(FILE).unwrap().settings
});

#[derive(Debug, Deserialize)]
pub struct Settings {
    /// Days from sowing to harvest, at the best temperature.
    pub growth_days: f64,
    /// The growth each stage starts from, in order.
    pub stages: Vec<(Stage, f64)>,
    /// By the name of the biome.
    pub fertility_start: HashMap<String, f64>,
    /// Points that the soil gains by itself in a day, under a crop and at rest.
    pub fertility_per_day: f64,
    pub fertility_rest_per_day: f64,
    /// How far it goes by itself.
    pub fertility_rest_max: f64,
    /// Points for one dose.
    pub manure: f64,
    /// A rest only counts the days above this temperature, in °C.
    pub rest_above: f64,
    /// The last cells that are near the farm, then only far.
    pub farm_near: u32,
    pub farm_far: u32,
    /// The part of the work that each cell of distance adds.
    pub travel_per_cell: f64,
    /// How many fields there may be between a field and its road.
    pub road_depth: u32,
    /// The age of the first fruits and of the full yield, in days.
    pub orchard_first_days: f64,
    pub orchard_full_days: f64,
    /// Hours to plant a cell for someone of level 7, and as much for each week of picking.
    pub orchard_h: f64,
    /// When the orchards flower, from 1 to 12, and the temperature that then costs them the year.
    pub bloom_month: u32,
    pub bloom_frost_below: f64,
    /// A ripe field waits this long, then loses this part of its harvest a day.
    pub spoil_after_days: f64,
    pub spoil_per_day: f64,
    /// The part of the work of a cycle that each task takes.
    pub task_shares: HashMap<Task, f64>,
    /// The stages from which the crop asks for care once more.
    pub care_from: Vec<Stage>,
    /// Kilos of a dose of manure.
    pub manure_kilos: f64,
    /// Between two pickings of an orchard.
    pub picking_days: f64,
}

/// The fertility of a land never worked. Nothing where no plant can live.
pub fn starting_fertility(biome: BiomeTypeEnum) -> Option<f64> {
    FARMING.fertility_start.get(&format!("{biome:?}")).copied()
}
