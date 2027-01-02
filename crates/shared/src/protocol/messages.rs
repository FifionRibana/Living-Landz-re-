use serde::{Deserialize, Serialize};

use crate::EquipmentSlotEnum;
use crate::goods::Pace;
use crate::grid::GridCell;
use crate::protocol::{
    CharacterData, ColorData, GameDataPayload, InventoryItemData, PlayerData,
    TerritoryContourChunkData,
};
use crate::{
    ActionStatusEnum, ActionTypeEnum, BuildingData, BuildingTypeEnum, Manner, OrganizationSummary, ProfessionEnum,
    ResourceSpecificTypeEnum, RoadChunkSdfData, SlotPosition, StreetData, TerritoryBorderChunkSdfData,
    TerrainChunkId, UnitData, UpkeepRule,
};

// ─── Client → Server Messages ───────────────────────────────────────

/// Client requests a unit move. Replaces ClientMessage::ActionMoveUnit.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionMoveUnitMsg {
    pub unit_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
}

/// Client requests building construction. Replaces ClientMessage::ActionBuildBuilding.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionBuildBuildingMsg {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub building_type: BuildingTypeEnum,
}

/// Client requests road construction. Replaces ClientMessage::ActionBuildRoad.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionBuildRoadMsg {
    pub start_cell: GridCell,
    pub end_cell: GridCell,
}

/// Client requests resource harvesting. Replaces ClientMessage::ActionHarvestResource.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionHarvestResourceMsg {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub resource_specific_type: ResourceSpecificTypeEnum,
    pub unit_ids: Vec<u64>,
    pub manner: Manner,
}

/// Client requests resource crafting. Replaces ClientMessage::ActionCraftResource.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionCraftResourceMsg {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub recipe_id: String,
    pub quantity: u32,
    pub pace: Pace,
    /// Quality asked of the materials.
    pub least: f64,
    pub unit_ids: Vec<u64>,
    pub manner: Manner,
}

/// Client requests unit training. Replaces ClientMessage::ActionTrainUnit.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionTrainUnitMsg {
    pub unit_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub target_profession: ProfessionEnum,
    pub manner: Manner,
}

/// Client requests exploration. Replaces ClientMessage::ActionExplore.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionExploreMsg {
    pub cell: GridCell,
    pub radius: i32,
}

// ─── Server → Client Messages ───────────────────────────────────────

/// Server reports action status (Pending, InProgress, Completed, Failed).
/// Replaces ServerMessage::ActionStatusUpdate for lightyear-routed actions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionStatusMsg {
    pub action_id: u64,
    pub player_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub status: ActionStatusEnum,
    pub action_type: ActionTypeEnum,
    pub completion_time: u64,
    pub action_name: Option<String>,
    pub unit_ids: Vec<u64>,
    /// The field they are on, for a farm's work.
    pub field: Option<GridCell>,
}

/// Server reports an action error.
/// Replaces ServerMessage::ActionError for lightyear-routed actions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionErrorMsg {
    pub reason: String,
}

/// The people given an order are tired, or refuse it: nothing started, the player decides.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OrderQuestionMsg {
    /// Someone refused; else they are only tired.
    pub refused: bool,
    /// One line each.
    pub lines: Vec<String>,
}

/// People who left the domain for good.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UnitsGoneMsg {
    pub unit_ids: Vec<u64>,
}

/// Server notifies a non-lord unit moved.
/// Replaces ServerMessage::UnitPositionUpdated for lightyear-routed actions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UnitPositionUpdatedMsg {
    pub unit_id: u64,
    pub from_cell: GridCell,
    pub from_chunk: TerrainChunkId,
    pub to_cell: GridCell,
    pub to_chunk: TerrainChunkId,
}

/// Server notifies an action completed (broadcast to chunk).
/// Replaces ServerMessage::ActionCompleted for lightyear-routed actions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionCompletedMsg {
    pub action_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub action_type: ActionTypeEnum,
}

// ─── Post-login data Messages (server → client) ─────────────────────

/// Sent by server after lightyear connection is verified.
/// Contains player identity and character info.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LoginSuccessMsg {
    pub player: PlayerData,
    pub character: Option<CharacterData>,
}

/// Lord unit data — sent after connection.
/// None if the player hasn't created a lord yet.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LordDataMsg {
    pub lord: Option<UnitData>,
}

/// Player's organization data — sent after connection.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PlayerOrganizationDataMsg {
    pub organization: Option<OrganizationSummary>,
}

/// Static game data (items, recipes, costs, yields) — sent once after connection.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GameDataMsg {
    pub payload: GameDataPayload,
}

// ─── Bulk data Messages ─────────────────────────────────────────────
// Bulk terrain/ocean/lake/global data now travels via HTTP (see #193).
// Only exploration patches remain on lightyear (incremental updates).

/// Internal struct used by the client to buffer terrain chunk data from HTTP.
/// Not a lightyear message — kept here for shared access between game_client and streaming.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainChunkDataMsg {
    pub chunk_id: TerrainChunkId,
    pub compressed_data: Vec<u8>,
}

/// Incremental exploration patch — sent on ExplorationChannel.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ExplorationPatchMsg {
    pub patch_x: i32,
    pub patch_y: i32,
    pub patch_width: i32,
    pub patch_height: i32,
    pub compressed_data: Vec<u8>,
}

// ─── Client → Server request Messages ────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RequestInventoryMsg {
    pub unit_id: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RequestOrganizationAtCellMsg {
    pub cell: GridCell,
}

// ─── Server → Client event Messages (#137 Step 2) ───────────────────

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InventoryDataMsg {
    pub unit_id: u64,
    pub items: Vec<InventoryItemData>,
}

/// A building of the domain that needs care.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct WornBuilding {
    pub cell: GridCell,
    pub building_type_id: i16,
    pub condition: f32,
}

/// The wild animals that the player's people see, and the tracks their hunters read: all of them,
/// each time something changes. Nothing else is ever told.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WildlifeMsg {
    pub herds: Vec<crate::wildlife::HerdView>,
    pub tracks: Vec<crate::wildlife::Track>,
    /// Everyone sees it in the sky, but not before it comes.
    pub wolf_moon: bool,
}

/// The flocks of the player's domain: all of them, each time something changes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct FlocksMsg(pub Vec<crate::wildlife::FlockView>);

/// The player protects the flock or the field of a cell.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct ProtectMsg {
    pub cell: GridCell,
    pub what: Protection,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    FenceFlock,
    /// For the night, or not any more.
    Indoors(bool),
    /// All the cells of the field that have none yet.
    FenceField,
}

/// All of them, the most worn first.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WornBuildingsMsg(pub Vec<WornBuilding>);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UnitProfessionChangedMsg {
    pub unit_id: u64,
    pub new_profession: ProfessionEnum,
    pub new_avatar_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UnitWorkStatusUpdateMsg {
    pub unit_id: u64,
    pub working_on_action_id: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RoadChunkSdfUpdateMsg {
    pub terrain_name: String,
    pub chunk_id: TerrainChunkId,
    pub road_sdf_data: RoadChunkSdfData,
}

/// What stands on a cell now, a site included; nothing if it was removed. Sent to everyone.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BuildingUpdateMsg {
    pub cell: GridCell,
    pub building: Option<BuildingData>,
}

/// The streets of a chunk and of two cells around it, all of them: they replace the former
/// ones. Apart from the picture of the roads, which weighs 4 MB.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StreetsUpdateMsg {
    pub chunk_id: TerrainChunkId,
    pub streets: Vec<StreetData>,
}

/// Fields that changed, those given back to the grass included. Sent to everyone.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FieldsUpdateMsg(pub Vec<crate::farming::Field>);

/// The land of the player, what it lacks, and who is beside. Empty without a domain.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DomainMsg {
    pub cells: Vec<GridCell>,
    pub others: Vec<Neighbour>,
    /// The buildings that no street reaches, with their type.
    pub isolated: Vec<(GridCell, i16)>,
    /// The market places that are open.
    pub markets: Vec<GridCell>,
}

/// What another domain holds near ours.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Neighbour {
    pub name: String,
    pub cells: Vec<GridCell>,
}

/// Takes away the street between two cells, along the streets.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct EraseStreetMsg {
    pub from: GridCell,
    pub to: GridCell,
}

/// Cells painted in one gesture, to grow a plant there or to give them back to the grass.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PaintFieldsMsg {
    pub plant: Option<i16>,
    pub cells: Vec<GridCell>,
}

/// People tend the fields of the farm on this cell.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TendFieldsMsg {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub unit_ids: Vec<u64>,
    pub manner: Manner,
}

/// What the field around this cell grows next, in order; 0 is a rest.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SetRotationMsg {
    pub cell: GridCell,
    pub rotation: Vec<i16>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TerritoryContourUpdateMsg {
    pub chunk_id: TerrainChunkId,
    pub contours: Vec<TerritoryContourChunkData>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TerritoryBorderSdfUpdateMsg {
    pub chunk_id: TerrainChunkId,
    pub border_sdf_data_list: Vec<TerritoryBorderChunkSdfData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TerritoryBorderCellsMsg {
    pub organization_id: u64,
    pub border_cells: Vec<GridCell>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PopulationChangedMsg {
    pub organization_id: u64,
    pub new_population: i32,
    pub named_unit_count: i32,
    pub population_capacity: i32,
    pub immigrant: Option<UnitData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HamletFoundedMsg {
    pub organization_id: u64,
    pub name: String,
    pub headquarters: GridCell,
    pub territory_cells: Vec<GridCell>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HamletFoundErrorMsg {
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OrganizationAtCellMsg {
    pub cell: GridCell,
    pub organization: Option<OrganizationSummary>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UnitSlotUpdatedMsg {
    pub unit_id: u64,
    pub cell: GridCell,
    pub slot_position: Option<SlotPosition>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DebugOrganizationCreatedMsg {
    pub organization_id: u64,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DebugOrganizationDeletedMsg {
    pub organization_id: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DebugUnitSpawnedMsg {
    pub unit_data: UnitData,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DebugErrorMsg {
    pub reason: String,
}

// ─── Remaining client → server commands (migrated from tungstenite) ──

/// Client requests lord creation (character creation flow).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CreateLordMsg {
    pub first_name: String,
    pub gender: String,
    pub portrait_layers: String,
}

/// Client requests hamlet founding.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FoundHamletMsg;

/// Client moves a unit from one slot to another on the same cell.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MoveUnitToSlotMsg {
    pub unit_id: u64,
    pub cell: GridCell,
    pub from_slot: SlotPosition,
    pub to_slot: SlotPosition,
}

/// Client assigns a unit to a slot on a cell.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AssignUnitToSlotMsg {
    pub unit_id: u64,
    pub cell: GridCell,
    pub slot: SlotPosition,
}

/// Client sends a chat/action message.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SendMessageMsg {
    pub content: String,
}

/// Debug: create organization.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DebugCreateOrganizationMsg {
    pub name: String,
    pub organization_type: crate::OrganizationType,
    pub cell: GridCell,
    pub parent_organization_id: Option<u64>,
}

/// Debug: delete organization.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DebugDeleteOrganizationMsg {
    pub organization_id: u64,
}

/// Debug: spawn unit.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DebugSpawnUnitMsg {
    pub cell: GridCell,
}

/// Server response: lord created successfully.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LordCreatedMsg {
    pub unit_data: UnitData,
}

/// Server response: lord creation failed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LordCreateErrorMsg {
    pub reason: String,
}

// ─── Destroy / Liquidate messages (#216) ────────────────────────────

/// Client requests building destruction.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DestroyBuildingMsg {
    pub cell: GridCell,
}

/// Server confirms building destroyed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BuildingDestroyedMsg {
    pub cell: GridCell,
    pub building_id: u64,
    pub new_population: i32,
    pub population_capacity: i32,
}

/// Client requests organization liquidation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LiquidateOrganizationMsg;

/// The player stops a work, which would otherwise repeat by itself, or the site of a building.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StopWorkMsg {
    pub action_id: u64,
}

/// The player gives an object to someone, or takes back what they have there.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct EquipItemMsg {
    pub unit_id: u64,
    pub slot: EquipmentSlotEnum,
    pub instance_id: Option<u64>,
}

/// The player says when craftsmen repair by themselves, in the domain they lead.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SetUpkeepMsg(pub UpkeepRule);

/// Client plays with the time of actions. The server listens in dev mode only.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum DebugTimeMsg {
    /// How many times faster the actions to come run.
    Speed(u64),
    /// End this action now.
    Finish(u64),
}

/// Server confirms organization liquidated.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OrganizationLiquidatedMsg {
    pub organization_id: u64,
    pub affected_chunks: Vec<TerrainChunkId>,
}