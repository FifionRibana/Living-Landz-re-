use bevy::prelude::*;
use shared::protocol::InventoryItemData;
use shared::protocol::messages::WornBuilding;
use std::collections::HashMap;

/// What people carry, pile by pile, as the server last told it.
#[derive(Resource, Default)]
pub struct InventoryCache {
    inventories: HashMap<u64, Vec<InventoryItemData>>,
    /// The buildings of the domain that need care, the most worn first; nothing until told.
    pub worn_buildings: Option<Vec<WornBuilding>>,
}

impl InventoryCache {
    pub fn set_inventory(&mut self, unit_id: u64, items: Vec<InventoryItemData>) {
        self.inventories.insert(unit_id, items);
    }

    pub fn get_inventory(&self, unit_id: u64) -> Option<&Vec<InventoryItemData>> {
        self.inventories.get(&unit_id)
    }
}
