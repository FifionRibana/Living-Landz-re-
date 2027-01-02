use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::WILDLIFE;
use crate::grid::GridCell;

/// A square of 24 × 24 cells, about a kilometre: columns to the east, rows to the north.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode, Serialize, Deserialize)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
}

impl Zone {
    pub fn of(cell: GridCell) -> Self {
        let row = cell.r + cell.q.div_euclid(2);
        Self { x: cell.q.div_euclid(WILDLIFE.zone_cells), y: row.div_euclid(WILDLIFE.zone_cells) }
    }

    pub fn cells(self) -> impl Iterator<Item = GridCell> {
        let side = WILDLIFE.zone_cells;
        (0..side * side).map(move |i| {
            let q = self.x * side + i % side;
            GridCell { q, r: self.y * side + i / side - q.div_euclid(2) }
        })
    }

    /// The place of a cell of the zone among its [`cells`](Self::cells).
    pub fn index(self, cell: GridCell) -> usize {
        let side = WILDLIFE.zone_cells;
        let row = cell.r + cell.q.div_euclid(2);
        (row.rem_euclid(side) * side + cell.q.rem_euclid(side)) as usize
    }

    /// The eight zones around.
    pub fn neighbors(self) -> impl Iterator<Item = Zone> {
        (0..9)
            .filter(|i| *i != 4)
            .map(move |i| Zone { x: self.x + i % 3 - 1, y: self.y + i / 3 - 1 })
    }
}
