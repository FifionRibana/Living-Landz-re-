use bevy::{prelude::*, sprite_render::Material2dPlugin};

use crate::grid::input;
use crate::grid::materials::{HexHighlightMaterial, HexPulseMaterial};
use crate::states::{AppState, GameView};

pub struct GridInputPlugin;

impl Plugin for GridInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<HexHighlightMaterial>::default())
            .add_plugins(Material2dPlugin::<HexPulseMaterial>::default())
            .init_resource::<input::handlers::PointedCell>()
            .add_systems(Startup, input::systems::spawn_hex_indicators)
            .add_systems(
                Update,
                (
                    input::handlers::paint_fields,
                    input::handlers::handle_hexagon_selection,
                    input::handlers::handle_cell_view_entry,
                    input::handlers::handle_map_right_click,
                    input::systems::update_hover_hexagon,
                    input::systems::update_selected_hexagons,
                    input::systems::animate_hexagons,
                )
                    .chain()
                    .run_if(in_state(AppState::InGame).and(in_state(GameView::Map))),
            );
    }
}
