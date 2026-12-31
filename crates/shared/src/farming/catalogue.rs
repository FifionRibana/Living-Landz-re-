use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

/// Everything that can be grown: `farming.crops`. The code knows none by name.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Farming {
    pub crops: Vec<Crop>,
    pub orchards: Vec<Orchard>,
}

impl Farming {
    pub fn plant(&self, id: i16) -> Option<Plant<'_>> {
        let crop = self.crops.iter().find(|crop| crop.id == id).map(Plant::Crop);
        crop.or_else(|| self.orchards.iter().find(|orchard| orchard.id == id).map(Plant::Orchard))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Plant<'a> {
    Crop(&'a Crop),
    Orchard(&'a Orchard),
}

/// A plant that is sown and harvested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub id: i16,
    pub slug: String,
    pub kind: CropKind,
    /// What it gives.
    pub item: i32,
    pub params: CropParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CropParams {
    /// It starts to grow above the first one and is at its best at the second, in °C.
    pub temp_min: f64,
    pub temp_best: f64,
    pub frost_kills_below: f64,
    pub water: CropWater,
    /// Kilos from a cell, on an ordinary soil and for a farmer of level 9.
    #[serde(rename = "yield")]
    pub kilos: f64,
    /// Points of fertility that a harvest takes; some plants give instead.
    pub soil_cost: f64,
    /// Hours of a whole cycle for a farmer of level 7.
    pub work_h: f64,
    /// Its colours, as "#rrggbb".
    pub ripe: String,
    pub flower: Option<String>,
    /// Between two rows.
    pub row_m: f32,
    pub pattern: Pattern,
    pub height_m: f32,
}

/// Fruit trees, in rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Orchard {
    pub id: i16,
    pub slug: String,
    pub item: i32,
    pub params: OrchardParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrchardParams {
    /// The species, in `buildings.tree_types`: it gives the pictures and the name.
    pub tree_type_id: i16,
    /// Mean over the year, in °C.
    pub temp_min: f64,
    pub temp_max: f64,
    /// When it gives fruits, from 1 to 12.
    pub months: Vec<u32>,
    /// Kilos from a cell in a week of these months.
    #[serde(rename = "yield")]
    pub kilos: f64,
    /// Between two trees.
    pub spacing_m: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CropKind {
    Cereal,
    Fibre,
    Fine,
    Table,
    Fodder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CropWater {
    Any,
    Likes,
    Dry,
    Flooded,
}

/// How its rows are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
pub enum Pattern {
    #[serde(rename = "plein")]
    Full,
    #[serde(rename = "rang")]
    Rows,
    #[serde(rename = "touffe")]
    Tufts,
}
