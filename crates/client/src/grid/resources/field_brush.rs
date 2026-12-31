use bevy::prelude::*;
use shared::farming::{Reach, Refusal};
use shared::grid::GridCell;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    /// Grow a plant.
    Plant(i16),
    /// Give fields back to the grass.
    Grass,
}

/// The fields being painted on the map.
#[derive(Resource, Default)]
pub struct FieldBrush {
    /// Nothing: a click chooses a cell, as usual.
    pub tool: Option<Tool>,
    /// In the order they were painted.
    pub cells: Vec<GridCell>,
    /// The cell under the cursor.
    pub under: Option<GridCell>,
}

/// What each painted cell is worth, in the same order.
#[derive(Resource, Default, PartialEq)]
pub struct Verdicts(pub Vec<(GridCell, Verdict)>);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    /// How far the farm is.
    Field(Reach),
    Refused(Refusal),
    /// It goes back to the grass.
    Grass,
}

impl Verdicts {
    /// The cells the server is asked to change.
    pub fn accepted(&self) -> Vec<GridCell> {
        let kept = self.0.iter().filter(|(_, verdict)| !matches!(verdict, Verdict::Refused(_)));
        kept.map(|(cell, _)| *cell).collect()
    }
}
