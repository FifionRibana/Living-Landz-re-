use bevy::prelude::*;
use shared::grid::pathfinding::{NeighborType, PathfindingOptions, find_path};
use shared::grid::{GridCell, GridConfig};

use crate::grid::resources::{RoadPreview, SelectedHexes};
use crate::states::Overlay;
use crate::ui::screens::Nav;

/// While streets are being drawn, show the one from the first cell chosen to the last.
pub fn update_road_preview(
    selected: Res<SelectedHexes>,
    mut preview: ResMut<RoadPreview>,
    overlay: Res<State<Overlay>>,
    nav: Res<Nav>,
) {
    let drawing = *overlay.get() == Overlay::Works && nav.draws_streets();
    let cells: Vec<_> = selected.ids.iter().map(GridCell::from_hex).collect();
    let path = match (cells.first(), cells.last()) {
        _ if !drawing => vec![],
        (Some(first), Some(last)) if first == last => vec![*first],
        (Some(first), Some(last)) => {
            let options = PathfindingOptions {
                neighbor_type: NeighborType::Both,
                ..default()
            };
            find_path(*first, *last, options).unwrap_or_default()
        }
        _ => vec![],
    };
    if preview.path != path {
        preview.path = path;
    }
}

pub fn draw_road_preview(preview: Res<RoadPreview>, grid: Res<GridConfig>, mut gizmos: Gizmos) {
    let center = |cell: &GridCell| grid.layout.hex_to_world_pos(cell.to_hex());
    let points: Vec<_> = preview.path.iter().map(center).collect();
    let color = Color::srgb(1.0, 0.8, 0.2);
    if let Ok(curve) = CubicCardinalSpline::new_catmull_rom(points.clone()).to_curve() {
        gizmos.linestrip_2d(curve.iter_positions(points.len() * 8), color);
    }
    for point in points {
        gizmos.circle_2d(point, 7.0, Color::WHITE);
    }
}
