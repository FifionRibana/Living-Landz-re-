use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::BiomeTypeEnum;

/// A wild animal: `wildlife.species`. The numbers of a zone follow the order of the species.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Species {
    pub id: i16,
    pub slug: String,
    pub params: SpeciesParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeciesParams {
    pub diet: Diet,
    /// How much it likes each biome; it lives in no other.
    pub biomes: HashMap<BiomeTypeEnum, f64>,
    /// Mean over the year, in °C.
    pub temp_min_c: f64,
    pub temp_max_c: f64,
    /// The smallest and the largest herd.
    pub group: [u16; 2],
    /// It smells people from this many cells.
    pub senses: i32,
    pub temper: Temper,
    pub active: Active,
    pub minutes_per_cell: f64,
    /// What a hunter brings back from one: meat, hide, pelt, antler or ivory.
    #[serde(default)]
    pub loot: HashMap<String, i32>,
}

/// What it does in front of people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Temper {
    /// Comes at night, when it is hungry enough.
    Pack,
    /// Stands its ground.
    Bold,
    Sly,
    Shy,
    Stubborn,
}

/// When it walks; it rests near its den the rest of the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Active {
    Day,
    /// At dawn and in the evening.
    Dusk,
    Night,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Diet {
    Leaves,
    Grass,
    Omnivore,
    Meat,
}
