use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::{
    ContourSegmentData, EquipmentSlotEnum, OrganizationSummary,
    TerrainChunkId, UnitData, grid::GridCell,
};

/// Simplified Player data for network protocol (without timestamps)
#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct PlayerData {
    pub id: i64,
    pub family_name: String,
    pub language_id: i16,
    pub coat_of_arms_id: Option<i64>,
    pub motto: Option<String>,
    pub origin_location: String,
}

/// Simplified Character data for network protocol (without timestamps)
#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct CharacterData {
    pub id: i64,
    pub player_id: i64,
    pub first_name: String,
    pub family_name: String,
    pub second_name: Option<String>,
    pub nickname: Option<String>,
    pub coat_of_arms_id: Option<i64>,
    pub image_id: Option<i64>,
    pub motto: Option<String>,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct ColorData {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorData {
    pub fn from_array(color: [f32; 4]) -> Self {
        Self {
            r: color[0],
            g: color[1],
            b: color[2],
            a: color[3],
        }
    }

    pub fn to_array(&self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

/// Territory contour data for a specific organization in a specific chunk
#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct TerritoryContourChunkData {
    pub organization_id: u64,
    pub chunk_id: TerrainChunkId,
    pub segments: Vec<ContourSegmentData>,
    pub border_color: ColorData,
    pub fill_color: ColorData,
}

// =============================================================================
// GAME DATA PAYLOAD
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameDataPayload {
    pub items: Vec<ItemDefinitionNet>,
    pub recipes: Vec<RecipeNet>,
    pub building_types: Vec<BuildingTypeNet>,
    pub construction_costs: Vec<ConstructionCostNet>,
    pub harvest_yields: Vec<HarvestYieldNet>,
    pub tree_species: Vec<crate::TreeSpecies>,
    /// Skills, trades, needs and traits.
    pub people: crate::people::Catalogue,
    /// What can be grown.
    pub farming: crate::farming::Farming,
    pub translations: Vec<TranslationEntry>,
    pub dev_mode: bool,
    /// How many times faster the actions run.
    pub speed_factor: u64,
    /// The days between the clock and the season of the game: dev mode only.
    pub season_shift: f64,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct ItemDefinitionNet {
    pub id: i32,
    pub name: String,
    pub item_type_id: i16,
    pub category_id: Option<i16>,
    pub weight_kg: f32,
    pub base_price: i32,
    pub is_perishable: bool,
    /// The share of it lost in a day.
    pub decay_per_day: f32,
    /// It has a condition, rather than a freshness.
    pub wears: bool,
    pub is_equipable: bool,
    pub equipment_slot_id: Option<i16>,
    pub is_craftable: bool,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct RecipeNet {
    pub id: i32,
    pub name: String,
    pub result_item_id: i32,
    pub result_quantity: i32,
    pub required_skill_id: Option<i16>,
    pub required_skill_level: i32,
    pub craft_duration_seconds: i32,
    pub required_building_type_id: Option<i16>,
    pub ingredients: Vec<RecipeIngredientNet>,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct RecipeIngredientNet {
    pub item_id: i32,
    pub quantity: i32,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct BuildingTypeNet {
    pub id: i16,
    pub category_id: i16,
    pub construction_duration_seconds: i32,
    /// The server accepts to build it.
    pub buildable: bool,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct ConstructionCostNet {
    pub building_type_id: i32,
    pub item_id: i32,
    pub quantity: i32,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct HarvestYieldNet {
    pub resource_specific_type_id: i16,
    pub result_item_id: i32,
    pub base_quantity: i32,
    pub required_profession_id: Option<i16>,
    pub skill_id: Option<i16>,
    pub duration_seconds: i32,
}

#[derive(Debug, Clone, Encode, Decode, Serialize, Deserialize)]
pub struct TranslationEntry {
    pub entity_type: String,
    pub entity_id: i32,
    pub language_id: i16,
    pub field: String,
    pub value: String,
}

// =============================================================================
// INVENTORY
// =============================================================================

/// A pile of goods, or an object that wears out: then it is alone.
#[derive(Debug, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct InventoryItemData {
    pub instance_id: u64,
    pub item_id: i32,
    pub quantity: i32,
    /// From 0 to 100, as the freshness.
    pub quality: f32,
    pub freshness: f32,
    /// Of one of them.
    pub weight_kg: f32,
    /// What is left of it after use, from 0 to 100.
    pub condition: f32,
    /// What a repair can give back: less and less.
    pub condition_max: f32,
    /// Who made it, and out of what: items and their quality.
    pub maker: Option<String>,
    pub made_of: Vec<(i32, f32)>,
    pub masterwork: bool,
    /// When it was made, in seconds, if someone signed it.
    pub made_at: Option<u64>,
    /// The days before it is rotten, for what goes bad: a year at most.
    pub days_left: Option<f32>,
    /// Who has it on them, and where.
    pub worn: Option<(u64, EquipmentSlotEnum)>,
    /// The farm it is in; nothing when the lord has it.
    pub stored: Option<GridCell>,
}
