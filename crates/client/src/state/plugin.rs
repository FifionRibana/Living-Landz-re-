// =============================================================================
// STATE - Plugin
// =============================================================================

use bevy::prelude::*;

use crate::states::AppState;

pub use super::resources;
pub use super::systems;

pub struct ClientStatePlugin;

impl Plugin for ClientStatePlugin {
    fn build(&self, app: &mut App) {
        app
            // ─── Global resources — needed before InGame ─────────────────
            .init_resource::<resources::ConnectionStatus>()
            .init_resource::<resources::PlayerInfo>()
            .init_resource::<resources::GameDataCache>()
            .init_resource::<resources::NotificationState>()
            .insert_resource(resources::GameTimeConfig::default())
            .insert_resource(resources::StreamingConfig::default())
            .add_systems(
                Startup,
                resources::setup_building_atlas,
            )
            // ─── World data — scoped to InGame ──────────────────────────
            .add_systems(OnEnter(AppState::InGame), init_world_resources)
            .add_systems(OnExit(AppState::InGame), cleanup_world_resources)
            // ─── Streaming — only InGame ────────────────────────────────
            .add_systems(
                Update,
                (
                    systems::unload_distant_chunks,
                    systems::request_chunks_around_camera,
                    // systems::track_hovered_cell_organization,
                    systems::track_camera_center_organization,
                )
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

fn init_world_resources(mut commands: Commands, player: Res<resources::PlayerInfo>) {
    // The lord is known before the chunk they stand on.
    let mut units = resources::UnitsDataCache::default();
    units.insert_units(player.lord.iter().cloned().collect());
    commands.insert_resource(resources::WorldCache::default());
    commands.insert_resource(resources::UnitsCache::default());
    commands.insert_resource(units);
    commands.insert_resource(resources::ActionTracker::default());
    commands.insert_resource(resources::CurrentOrganization::default());
    commands.insert_resource(resources::InventoryCache::default());
    commands.insert_resource(resources::UnitWorkState::default());
    commands.insert_resource(crate::ui::screens::outlook::Outlook::default());
}

fn cleanup_world_resources(mut commands: Commands) {
    commands.remove_resource::<resources::WorldCache>();
    commands.remove_resource::<resources::UnitsCache>();
    commands.remove_resource::<resources::UnitsDataCache>();
    commands.remove_resource::<resources::ActionTracker>();
    commands.remove_resource::<resources::CurrentOrganization>();
    commands.remove_resource::<resources::InventoryCache>();
    commands.remove_resource::<resources::UnitWorkState>();
    commands.remove_resource::<crate::ui::screens::outlook::Outlook>();
}
