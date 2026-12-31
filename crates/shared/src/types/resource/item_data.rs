use bincode::{Decode, Encode};
use std::collections::HashMap;

use crate::{EquipmentSlotEnum, ItemTypeEnum};

use super::{ResourceCategoryEnum};

// ============ ITEM (Définition d'item) ============
#[derive(Debug, Clone, Encode, Decode)]
pub struct ItemDefinition {
    pub id: i32,
    pub slug: String,
    pub name: String,
    pub item_type: ItemTypeEnum,
    pub category: Option<ResourceCategoryEnum>,

    // Propriétés physiques
    pub weight_kg: f32,
    pub volume_liters: f32,

    // Économie
    pub base_price: i32,

    // Périssabilité
    pub is_perishable: bool,
    pub base_decay_rate_per_day: f32, // 0.0 - 1.0
    /// The group that some places keep better.
    pub keeps_as: Option<String>,

    // Équipement
    pub is_equipable: bool,
    pub equipment_slot: Option<EquipmentSlotEnum>,
    /// It wears out when used, and has a history of its own.
    pub wears: bool,

    // Craft
    pub is_craftable: bool,

    // Description
    pub description: String,
    pub image_url: Option<String>,

    // Modificateurs de stats
    pub stat_modifiers: HashMap<String, i32>,
}

impl ItemDefinition {
    /// Obtient un modificateur de stat donné
    pub fn get_stat_modifier(&self, stat_name: &str) -> i32 {
        self.stat_modifiers.get(stat_name).copied().unwrap_or(0)
    }

    /// Vérifie si l'item peut être équipé dans un slot donné
    pub fn can_equip_in_slot(&self, slot: EquipmentSlotEnum) -> bool {
        if !self.is_equipable {
            return false;
        }
        if let Some(item_slot) = self.equipment_slot {
            item_slot == slot
        } else {
            false
        }
    }
}

// ============ RECIPE (Recette de craft) ============
#[derive(Debug, Clone, Default, Encode, Decode)]
pub struct Recipe {
    pub id: i32,
    pub name: String,
    pub description: String,

    // Résultat
    pub result_item_id: i32,
    pub result_quantity: i32,

    // Skill requis (units.skills)
    pub required_skill_id: Option<i16>,
    pub required_skill_level: i32,

    // Temps de craft
    pub craft_duration_seconds: i32,

    // Station requise (optionnel)
    pub required_building_type_id: Option<i16>,

    // Ingrédients
    pub ingredients: Vec<RecipeIngredient>,
}

#[derive(Debug, Clone, Encode, Decode)]
pub struct RecipeIngredient {
    pub item_id: i32,
    pub quantity: i32,
}

impl Recipe {
    /// Vérifie si le joueur a tous les ingrédients dans son inventaire
    pub fn has_ingredients(&self, inventory: &HashMap<i32, i32>) -> bool {
        self.ingredients.iter().all(|ingredient| {
            inventory
                .get(&ingredient.item_id)
                .map(|qty| *qty >= ingredient.quantity)
                .unwrap_or(false)
        })
    }
}
