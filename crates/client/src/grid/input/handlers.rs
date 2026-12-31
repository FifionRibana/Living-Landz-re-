use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::grid::resources::{FieldBrush, SelectedHexes};
use crate::state::resources::WorldCache;
use crate::states::GameView;
use crate::camera::MainCamera;
use crate::ui::resources::CellState;

use hexx::Hex;
use shared::farming::MAX_PAINTED;
use shared::grid::{GridCell, GridConfig};

/// Whether the cursor is on the interface: on any node that reacts to it, except the layers
/// said to let clicks through.
#[derive(SystemParam)]
pub struct OverUi<'w, 's>(
    Query<'w, 's, (&'static Interaction, Option<&'static Pickable>), With<Node>>,
);

impl OverUi<'_, '_> {
    pub fn get(&self) -> bool {
        self.0.iter().any(|(interaction, pickable)| {
            *interaction != Interaction::None && pickable.is_none_or(|p| p.should_block_lower)
        })
    }
}

pub fn handle_hexagon_selection(
    mut selected_hexes: ResMut<SelectedHexes>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    grid_config: Res<GridConfig>,
    game_view: Option<Res<State<GameView>>>,
    over_ui: OverUi,
    brush: Res<FieldBrush>,
) -> Result {
    if brush.tool.is_some() {
        return Ok(());
    }
    let Some(gv) = game_view else { return Ok(()) };
    if *gv.get() != GameView::Map {
        return Ok(());
    }

    if mouse_button.just_pressed(MouseButton::Left) {
        let window = windows.single()?;

        // Don't select hexagons if cursor is over UI
        if over_ui.get() {
            return Ok(());
        }
        let (camera, camera_transform) = cameras.single()?;

        if let Some(position) = window
            .cursor_position()
            .and_then(|p| camera.viewport_to_world_2d(camera_transform, p).ok())
        {
            let hovered_hex = grid_config.layout.world_pos_to_hex(position);
            // ✨ Ctrl + Click = Multi-select
            if keyboard.pressed(KeyCode::ControlLeft) || keyboard.pressed(KeyCode::ControlRight) {
                selected_hexes.toggle(hovered_hex);
            } else {
                // Single select
                if selected_hexes.is_selected(hovered_hex) && selected_hexes.selection_count() == 1
                {
                    selected_hexes.remove(hovered_hex);
                } else {
                    selected_hexes.clear();
                    selected_hexes.add(hovered_hex);
                }
            }
        }
    }

    // Delete = Deselect all
    if keyboard.just_pressed(KeyCode::Delete) {
        selected_hexes.clear();
    }
    Ok(())
}

/// With a brush in hand, the cells the cursor goes over while the button is down are painted; or
/// wiped, when it went down on a painted one.
pub fn paint_fields(
    mut brush: ResMut<FieldBrush>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    grid: Res<GridConfig>,
    over_ui: OverUi,
    // Where the cursor was, and whether it wipes.
    mut stroke: Local<Option<(Hex, bool)>>,
) {
    if brush.tool.is_none() || !mouse.pressed(MouseButton::Left) {
        *stroke = None;
    }
    if brush.tool.is_none() {
        return;
    }
    let at = window.cursor_position().and_then(|at| camera.0.viewport_to_world_2d(camera.1, at).ok());
    let hex = at.map(|at| grid.layout.world_pos_to_hex(at));
    let under = hex.filter(|_| !over_ui.get()).map(|hex| GridCell::from_hex(&hex));
    if brush.under != under {
        brush.under = under;
    }
    if mouse.just_pressed(MouseButton::Left)
        && let Some(cell) = under
    {
        *stroke = Some((cell.to_hex(), brush.cells.contains(&cell)));
    }
    if let (Some(to), Some((from, wipes))) = (hex, *stroke) {
        // A fast hand jumps over cells between two frames.
        for hex in from.line_to(to) {
            let cell = GridCell::from_hex(&hex);
            let painted = brush.cells.contains(&cell);
            if wipes && painted {
                brush.cells.retain(|one| *one != cell);
            } else if !wipes && !painted && brush.cells.len() < MAX_PAINTED {
                brush.cells.push(cell);
            }
        }
        *stroke = Some((to, wipes));
    }
}

/// Detect double-click on hexagons to enter cell view mode
pub fn handle_cell_view_entry(
    mouse_button: Res<ButtonInput<MouseButton>>,
    mut cell_state: ResMut<CellState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    grid_config: Res<GridConfig>,
    time: Res<Time>,
    over_ui: OverUi,
    mut last_click: Local<Option<(Hex, f32)>>,
    mut next_view: ResMut<NextState<GameView>>,
    game_view: Option<Res<State<GameView>>>,
    world_cache: Res<WorldCache>,
    brush: Res<FieldBrush>,
) {
    if brush.tool.is_some() {
        return;
    }
    let Some(gv) = game_view else { return };
    // Only the map is behind the cursor there
    if *gv.get() != GameView::Map {
        return;
    }

    if mouse_button.just_pressed(MouseButton::Left) {
        let Ok(window) = windows.single() else {
            return;
        };

        // Don't process clicks on UI
        if over_ui.get() {
            return;
        }

        let Ok((camera, camera_transform)) = cameras.single() else {
            return;
        };

        if let Some(position) = window
            .cursor_position()
            .and_then(|p| camera.viewport_to_world_2d(camera_transform, p).ok())
        {
            let clicked_hex = grid_config.layout.world_pos_to_hex(position);
            let current_time = time.elapsed_secs();

            // Check for double-click
            if let Some((last_hex, last_time)) = *last_click
                && last_hex == clicked_hex
                && (current_time - last_time) < 0.3
            {
                // Double-click detected!
                let cell = GridCell::from_hex(&clicked_hex);
                info!("Double-click detected on cell: q={}, r={}", cell.q, cell.r);

                cell_state.enter_view(
                    world_cache.get_cell(&cell).cloned(),
                    world_cache.building_in_use(&cell).cloned(),
                );
                next_view.set(GameView::Cell);
                *last_click = None;
                return;
            }

            // Store this click for potential double-click
            *last_click = Some((clicked_hex, current_time));
        }
    }
}

/// The cell under a right click, for one frame. The interface sends the chosen people there.
#[derive(Resource, Default)]
pub struct PointedCell(pub Option<GridCell>);

pub fn handle_map_right_click(
    mouse_button: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    grid_config: Res<GridConfig>,
    over_ui: OverUi,
    view: Res<State<GameView>>,
    mut pointed: ResMut<PointedCell>,
) {
    pointed.0 = window
        .cursor_position()
        .filter(|_| *view.get() == GameView::Map)
        .filter(|_| mouse_button.just_pressed(MouseButton::Right) && !over_ui.get())
        .and_then(|at| camera.0.viewport_to_world_2d(camera.1, at).ok())
        .map(|at| GridCell::from_hex(&grid_config.layout.world_pos_to_hex(at)));
}
