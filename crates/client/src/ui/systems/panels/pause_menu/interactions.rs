use bevy::prelude::*;
use lightyear::prelude::client::{Client, Disconnect};

use crate::state::resources::{ConnectionStatus, PlayerInfo};
use crate::states::{AppState, Overlay};

use super::setup::{DisconnectButton, ResumeButton};

/// Resume: close the pause overlay.
pub fn handle_resume_click(
    query: Query<&Interaction, (Changed<Interaction>, With<ResumeButton>)>,
    mut next_overlay: ResMut<NextState<Overlay>>,
) {
    for interaction in query.iter() {
        if *interaction == Interaction::Pressed {
            info!("Resuming game");
            next_overlay.set(Overlay::None);
        }
    }
}

/// Disconnect: leave the server, reset auth, return to Login.
pub fn handle_disconnect_click(
    mut commands: Commands,
    clients: Query<Entity, With<Client>>,
    query: Query<&Interaction, (Changed<Interaction>, With<DisconnectButton>)>,
    mut connection: ResMut<ConnectionStatus>,
    mut player: ResMut<PlayerInfo>,
    mut next_overlay: ResMut<NextState<Overlay>>,
    mut next_app_state: ResMut<NextState<AppState>>,
) {
    for interaction in query.iter() {
        if *interaction == Interaction::Pressed {
            info!("Player chose to disconnect");
            for entity in &clients {
                commands.trigger(Disconnect { entity });
            }
            connection.reset_auth();
            *player = PlayerInfo::default();
            next_overlay.set(Overlay::None);
            next_app_state.set(AppState::Login);
        }
    }
}
