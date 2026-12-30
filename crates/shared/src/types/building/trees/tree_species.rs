use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// A row of the catalogue of trees, `buildings.tree_types`. The code knows none by name.
#[derive(Debug, Clone, PartialEq, Encode, Decode, Serialize, Deserialize, FromRow)]
pub struct TreeSpecies {
    pub id: i16,
    pub slug: String,
    pub height_m: f32,
    pub evergreen: bool,
    /// Grows by itself.
    pub wild: bool,
    /// Can be planted in an orchard.
    pub orchard: bool,
    /// Mean over the year.
    pub temp_min_c: i16,
    pub temp_max_c: i16,
    pub water: TreeWater,
}

/// What a species wants from the water next to its cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum TreeWater {
    Any,
    /// Better along a river or a lake.
    Likes,
    /// Only along a river or a lake, or in a wetland.
    Bank,
    /// Only by the sea.
    Coast,
}

/// The trees of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Encode, Decode)]
pub struct Forest {
    /// Ids in the catalogue, the main species first. 0: none.
    pub species: [i16; 3],
    /// From 0 to 1.
    pub density: f32,
    /// In years.
    pub age: i16,
}
