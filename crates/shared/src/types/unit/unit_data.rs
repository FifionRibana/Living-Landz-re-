use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use crate::grid::GridCell;
use crate::TerrainChunkId;

use super::{EquipmentSlotEnum, ProfessionEnum};

// ============ UNIT (Unité/Personnage) ============
#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct UnitData {
    pub id: u64,
    pub player_id: Option<u64>, // None si NPC
    pub first_name: String,
    pub last_name: String,
    pub gender: String, // "male" or "female"
    pub level: i32,
    pub avatar_url: Option<String>,
    pub portrait_variant_id: Option<String>, // ID de la variante de portrait (ex: "02m", "01f")

    // Position
    pub current_cell: GridCell,
    pub current_chunk: TerrainChunkId,

    // Slot position within cell (optional)
    pub slot_type: Option<String>,
    pub slot_index: Option<i32>,

    // Profession
    pub profession: ProfessionEnum,

    // Argent
    pub money: i64,

    // Lord system
    pub is_lord: bool,
    pub portrait_layers: Option<String>,
}

impl UnitData {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    pub fn is_player_character(&self) -> bool {
        self.player_id.is_some()
    }

    pub fn is_npc(&self) -> bool {
        self.player_id.is_none()
    }

    /// Parse les indices de couches du portrait (bust, face, clothes, hair)
    pub fn parse_portrait_layers(&self) -> Option<[usize; 4]> {
        self.portrait_layers.as_ref().and_then(|s| {
            let parts: Vec<&str> = s.split(',').collect();
            if parts.len() == 4 {
                let indices: Result<Vec<usize>, _> = parts.iter().map(|p| p.trim().parse()).collect();
                indices.ok().map(|v| [v[0], v[1], v[2], v[3]])
            } else {
                None
            }
        })
    }

    /// Encode les indices de couches en string
    pub fn encode_portrait_layers(bust: usize, face: usize, clothes: usize, hair: usize) -> String {
        format!("{},{},{},{}", bust, face, clothes, hair)
    }
}

// ============ DERIVED STATS (Statistiques dérivées) ============
#[derive(Debug, Clone, Copy, Encode, Decode, Serialize, Deserialize)]
pub struct UnitDerivedStats {
    pub max_hp: i32,
    pub current_hp: i32,
    pub happiness: i32,      // 0-100
    pub mental_health: i32,  // 0-100
    pub base_inventory_capacity_kg: i32,
    pub current_weight_kg: f32,
}

impl Default for UnitDerivedStats {
    fn default() -> Self {
        Self {
            max_hp: 100,
            current_hp: 100,
            happiness: 50,
            mental_health: 100,
            base_inventory_capacity_kg: 50,
            current_weight_kg: 0.0,
        }
    }
}

impl UnitDerivedStats {
    /// Calcule la capacité d'inventaire totale
    /// (base + équipement + profession) sera calculée par le serveur
    pub fn total_inventory_capacity(&self, equipment_bonus: i32, profession_bonus: i32) -> i32 {
        self.base_inventory_capacity_kg + equipment_bonus + profession_bonus
    }

    pub fn is_overencumbered(&self, total_capacity: i32) -> bool {
        self.current_weight_kg > total_capacity as f32
    }

    pub fn hp_percentage(&self) -> f32 {
        if self.max_hp == 0 {
            0.0
        } else {
            (self.current_hp as f32 / self.max_hp as f32) * 100.0
        }
    }
}

// ============ INVENTORY ITEM (Item dans l'inventaire) ============
#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct InventoryItem {
    pub item_id: i32,
    pub quantity: i32,
}

// ============ EQUIPPED ITEM (Item équipé) ============
#[derive(Debug, Clone, Copy, Encode, Decode, Serialize, Deserialize)]
pub struct EquippedItem {
    pub slot: EquipmentSlotEnum,
    pub item_id: i32,
}
