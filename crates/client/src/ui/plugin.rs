// =============================================================================
// UI - Plugin
// =============================================================================

use bevy::input_focus::InputFocus;
use bevy::prelude::*;

use super::{carousel, systems};
use crate::grid::resources::SelectedHexes;
use crate::state::resources;
use crate::states::{AppState, GameView, Overlay};
use crate::ui::fabric::FabricPlugin;
use crate::ui::resources::{CellState, DragState, UnitSelectionState};
use crate::ui::screens::{Nav, ScreensPlugin};
use crate::ui::systems::panels::auth::AuthPlugin;
use crate::ui::systems::panels::character_creation::resources::CharacterCreationState;
use crate::ui::systems::panels::coat_of_arms_creation::resources::CoatOfArmsCreationState;
use crate::ui::widgets::WidgetsPlugin;
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy_ui_text_input::TextInputPlugin)
            // Auth screens managed by AuthPlugin via AuthScreen state
            .add_plugins(AuthPlugin)
            .add_plugins((FabricPlugin, WidgetsPlugin, ScreensPlugin))
            // ─── Character creation ───────────────────────────────────
            .add_systems(
                OnEnter(AppState::CharacterCreation),
                (
                    init_character_creation,
                    systems::panels::character_creation::setup_character_creation,
                )
                    .chain(),
            )
            .add_systems(
                OnExit(AppState::CharacterCreation),
                cleanup_character_creation,
            )
            .add_systems(
                Update,
                (
                    systems::panels::character_creation::handle_arrow_clicks,
                    systems::panels::character_creation::update_arrow_hover,
                    systems::panels::character_creation::handle_gender_click,
                    systems::panels::character_creation::update_gender_visuals,
                    systems::panels::character_creation::handle_random_all_click,
                    systems::panels::character_creation::update_random_all_hover,
                    systems::panels::character_creation::handle_random_name_click,
                    systems::panels::character_creation::update_random_name_hover,
                    systems::panels::character_creation::handle_back_click,
                    systems::panels::character_creation::update_back_hover,
                    systems::panels::character_creation::handle_validate_click,
                    systems::panels::character_creation::update_validate_hover,
                    systems::panels::character_creation::sync_name_input,
                    systems::panels::character_creation::push_name_to_input,
                    systems::panels::character_creation::update_counter_texts,
                    systems::panels::character_creation::update_preview_images,
                )
                    .run_if(in_state(AppState::CharacterCreation)),
            )
            // ─── Coat of arms creation ──────────────────────────────────
            .add_systems(
                OnEnter(AppState::CoatOfArmsCreation),
                (
                    init_coat_of_arms_creation,
                    systems::panels::coat_of_arms_creation::setup_coat_of_arms_creation,
                )
                    .chain(),
            )
            .add_systems(
                OnExit(AppState::CoatOfArmsCreation),
                cleanup_coat_of_arms_creation,
            )
            .add_systems(
                Update,
                (
                    systems::panels::coat_of_arms_creation::handle_heraldry_arrow_clicks,
                    systems::panels::coat_of_arms_creation::update_heraldry_arrow_hover,
                    systems::panels::coat_of_arms_creation::handle_coa_back_click,
                    systems::panels::coat_of_arms_creation::update_coa_back_hover,
                    systems::panels::coat_of_arms_creation::handle_coa_validate_click,
                    systems::panels::coat_of_arms_creation::update_coa_validate_hover,
                    systems::panels::coat_of_arms_creation::sync_motto_input,
                    systems::panels::coat_of_arms_creation::update_heraldry_counter_texts,
                    systems::panels::coat_of_arms_creation::update_heraldry_preview_images,
                )
                    .run_if(in_state(AppState::CoatOfArmsCreation)),
            )
            // ─── Startup: load atlases (resources, not entities) ─────────
            .add_systems(
                Startup,
                (resources::setup_gauge_atlas, resources::setup_moon_atlas).chain(),
            )
            // ─── View state resources — scoped to InGame ────────────────
            .add_systems(OnEnter(AppState::InGame), init_view_resources)
            .add_systems(OnExit(AppState::InGame), cleanup_view_resources)
            // ─── InGame lifecycle ────────────────────────────────────────
            // HUD (top bar, action bar, chat, cell details) spawns on InGame entry,
            // auto-despawned via DespawnOnExit(AppState::InGame)
            .add_systems(
                OnEnter(AppState::InGame),
                (systems::notifications::setup_notification_container,),
            )
            // ─── Notifications ──────────────────────────────────────────
            .add_systems(
                Update,
                (
                    systems::notifications::spawn_notifications,
                    systems::notifications::despawn_notifications,
                )
                    .run_if(in_state(AppState::InGame)),
            )
            // ─── GameView panel lifecycle ─────────────────────────────────
            // Each panel spawns on OnEnter and is auto-despawned via DespawnOnExit
            .add_systems(
                OnEnter(GameView::Cell),
                (
                    systems::panels::setup_cell_panel,
                    systems::panels::setup_cell_layout,
                    systems::panels::setup_cell_slots,
                )
                    .chain(),
            )
            .add_systems(
                OnEnter(GameView::Domain),
                systems::panels::setup_management_panel,
            )
            .add_systems(
                Update,
                (
                    systems::panels::update_population_text,
                    systems::panels::handle_liquidate_button,
                )
                    .run_if(in_state(GameView::Domain)),
            )
            .add_systems(
                OnEnter(GameView::Messages),
                systems::panels::setup_messages_panel,
            )
            // Carousel handling
            .add_systems(
                Update,
                (
                    carousel::systems::handle_carousel_scroll,
                    carousel::systems::update_carousel_items,
                    carousel::systems::update_carousel_icons,
                    // carousel::systems::apply_carousel_snap, // Disabled cause it reacts too quickly even when increasing the no scroll timer
                )
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                OnEnter(GameView::Settings),
                systems::panels::setup_settings_panel,
            )
            .add_systems(
                OnEnter(GameView::Production),
                systems::panels::setup_inventory_panel,
            )
            .add_systems(
                Update,
                systems::panels::update_inventory_panel.run_if(in_state(GameView::Production)),
            )
            // ─── Pause menu overlay ────────────────────────────────────
            .add_systems(
                OnEnter(Overlay::PauseMenu),
                systems::panels::pause_menu::setup_pause_menu,
            )
            .add_systems(
                Update,
                (
                    systems::panels::pause_menu::handle_resume_click,
                    systems::panels::pause_menu::handle_disconnect_click,
                    systems::panels::pause_menu::update_pause_button_hover,
                )
                    .run_if(in_state(Overlay::PauseMenu)),
            )
            // Clean up when leaving Cell view
            .add_systems(
                OnExit(GameView::Cell),
                (
                    on_exit_cell_view,
                    systems::panels::cleanup_cell_scene_visuals,
                ),
            )
            // ─── Update systems ──────────────────────────────────────────
            // Global ESC handler
            .add_systems(Update, handle_escape_key.run_if(in_state(AppState::InGame)))
            // Cell view systems — only run in GameView::Cell
            .add_systems(
                Update,
                (
                    systems::panels::setup_cell_layout
                        .run_if(resource_exists::<CellState>.and(resource_changed::<CellState>)),
                    systems::panels::setup_cell_slots
                        .before(systems::panels::setup_cell_layout)
                        .run_if(resource_exists::<CellState>.and(resource_changed::<CellState>)),
                    systems::panels::update_unit_portraits,
                    systems::panels::update_slot_occupancy,
                    systems::panels::apply_hex_mask_to_portraits
                        .before(systems::panels::update_unit_portraits),
                    systems::panels::compose_portrait_layers
                        .before(systems::panels::update_unit_portraits),
                    systems::panels::sync_slot_hierarchy_on_relation_change,
                    systems::panels::sync_slot_visuals,
                    systems::panels::auto_assign_unslotted_units
                        .run_if(resource_exists::<CellState>.and(resource_changed::<CellState>)),
                )
                    .run_if(in_state(GameView::Cell)),
            );
    }
}

/// Clean up cell state when leaving cell view.
fn on_exit_cell_view(
    mut cell_state: Option<ResMut<CellState>>,
    mut input_focus: ResMut<InputFocus>,
) {
    info!("Exit cell view");
    if let Some(ref mut cell_state) = cell_state {
        cell_state.exit_view();
    }
    // Selection is intentionally preserved across views
    input_focus.0 = None;
}

fn init_view_resources(mut commands: Commands) {
    commands.insert_resource(CellState::default());
    commands.insert_resource(DragState::default());
    commands.insert_resource(super::resources::UnitSelectionState::default());
}

fn cleanup_view_resources(mut commands: Commands) {
    commands.remove_resource::<CellState>();
    commands.remove_resource::<DragState>();
    commands.remove_resource::<super::resources::UnitSelectionState>();
}

fn init_character_creation(mut commands: Commands) {
    commands.insert_resource(CharacterCreationState::default());
}

fn cleanup_character_creation(mut commands: Commands) {
    commands.remove_resource::<CharacterCreationState>();
}

fn init_coat_of_arms_creation(mut commands: Commands) {
    commands.insert_resource(CoatOfArmsCreationState::default());
}

fn cleanup_coat_of_arms_creation(mut commands: Commands) {
    commands.remove_resource::<CoatOfArmsCreationState>();
}

/// Global ESC handler for in-game.
/// Each press goes back one step; from the bare map, it opens the pause menu.
fn handle_escape_key(
    keyboard: Res<ButtonInput<KeyCode>>,
    game_view: Option<Res<State<GameView>>>,
    overlay: Option<Res<State<Overlay>>>,
    mut next_view: ResMut<NextState<GameView>>,
    mut next_overlay: ResMut<NextState<Overlay>>,
    mut nav: ResMut<Nav>,
    cells: Res<SelectedHexes>,
    mut people: ResMut<UnitSelectionState>,
) {
    if !keyboard.just_pressed(KeyCode::Escape) {
        return;
    }

    // Priority 1: close pause menu if open
    if let Some(ref ov) = overlay
        && *ov.get() == Overlay::PauseMenu
    {
        info!("Closing pause menu");
        next_overlay.set(Overlay::None);
        return;
    }

    // Priority 2: close what is open, then go back to the map
    if overlay.is_some_and(|open| *open.get() != Overlay::None) {
        next_overlay.set(Overlay::None);
        return;
    }
    let view = game_view.map(|view| *view.get());
    if matches!(view, Some(GameView::Map | GameView::Cell)) && nav.step_back() {
        return;
    }
    if view.is_some_and(|view| view != GameView::Map) {
        next_view.set(GameView::Map);
        return;
    }
    if !nav.closed && !cells.ids.is_empty() {
        nav.closed = true;
        return;
    }
    if people.has_selection() {
        people.clear();
        return;
    }

    // Priority 3: open pause menu
    info!("Opening pause menu");
    next_overlay.set(Overlay::PauseMenu);
}
