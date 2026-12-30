use bevy::prelude::*;
use hexx::Hex;

#[derive(Resource, Default)]
pub struct SelectedHexes {
    /// In click order: a road goes from the first cell to the last.
    pub ids: Vec<Hex>,
}

impl SelectedHexes {
    pub fn add(&mut self, hex: Hex) {
        if !self.ids.contains(&hex) {
            self.ids.push(hex);
        }
    }

    pub fn remove(&mut self, hex: Hex) {
        self.ids.retain(|id| *id != hex);
    }

    pub fn toggle(&mut self, hex: Hex) {
        if self.ids.contains(&hex) {
            self.remove(hex);
        } else {
            self.add(hex);
        }
    }

    pub fn clear(&mut self) {
        self.ids.clear();
    }

    pub fn selection_count(&self) -> usize {
        self.ids.len()
    }

    pub fn is_selected(&self, hex: Hex) -> bool {
        self.ids.contains(&hex)
    }
}