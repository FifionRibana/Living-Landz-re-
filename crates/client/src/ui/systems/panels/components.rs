use bevy::prelude::*;

/// The view inside a cell.
#[derive(Component)]
pub struct CellViewPanel;

#[derive(Component)]
pub struct ManagementPanel;

#[derive(Component)]
pub struct MessagesPanel;

#[derive(Component)]
pub struct SettingsPanel;

#[derive(Component)]
pub struct InventoryPanel;

#[derive(Component)]
pub struct InventoryItemRow {
    pub item_id: i32,
}
