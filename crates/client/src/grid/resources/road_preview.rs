use bevy::prelude::*;
use shared::grid::GridCell;

/// The cells of the street being drawn.
#[derive(Resource, Default)]
pub struct RoadPreview {
    pub path: Vec<GridCell>,
}
