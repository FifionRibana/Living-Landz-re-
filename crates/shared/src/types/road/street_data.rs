use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use crate::grid::GridCell;

/// A piece of street, between the centres of two cells. Such a pair stays the same when
/// the street gets longer, unlike the segments of the database.
#[derive(Debug, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct StreetData {
    /// The smaller one first, by (q, r).
    pub cells: [GridCell; 2],
    /// In world units, from the first cell to the second.
    pub points: Vec<[f32; 2]>,
    /// The one drawn on the map, in world units.
    pub width: f32,
    pub paved: bool,
}
