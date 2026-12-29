use bevy::state::state_scoped::DespawnOnExit;
use bevy::prelude::*;

use super::{
    action_bar::setup_action_bar, action_panel_setup::setup_action_panel,
    chat_panel_setup::setup_chat_panel, top_bar::setup_action_menu,
};
use crate::states::AppState;

pub fn setup_ui(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    commands
        .spawn((
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            Pickable {
                should_block_lower: false,
                is_hoverable: false,
            },
            BackgroundColor(Color::NONE),
            DespawnOnExit(AppState::InGame),
        ))
        .with_children(|parent| {
            // Top bar
            setup_action_menu(parent, &asset_server);

            // Action bar (left sidebar)
            setup_action_bar(parent, &asset_server);

            // Action panel (bottom, with tabs)
            setup_action_panel(parent, &asset_server);

            // Chat panel and icon
            setup_chat_panel(parent, &asset_server);
        });
}
