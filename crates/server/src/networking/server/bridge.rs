use shared::goods::Pace;
use shared::grid::GridCell;
use shared::{
    ActionStatusEnum, ActionTypeEnum, BuildingTypeEnum, Manner, ProfessionEnum, ResourceSpecificTypeEnum,
    TerrainChunkId,
};
use shared::protocol::InventoryItemData;
use shared::protocol::messages::{DomainMsg, EquipItemMsg, EraseStreetMsg, PaintFieldsMsg, ProtectMsg, SetRotationMsg, TendFieldsMsg};
use shared::protocol::combat::FightChoiceMsg;
use shared::protocol::components::LordLook;
use shared::protocol::people::{ForecastMsg, PeopleMsg, RequestForecastMsg};

// ─── tokio → Bevy events (existing + new) ───────────────────────────

pub enum BridgeEvent {
    /// Player logged in — spawn their lord as a replicated entity.
    SpawnLord {
        player_id: u64,
        chunk: TerrainChunkId,
        cell: GridCell,
        look: LordLook,
    },
    /// ActionMoveUnit completed — update the lord's position in ECS.
    UpdateLordPosition {
        player_id: u64,
        to_chunk: TerrainChunkId,
        to_cell: GridCell,
    },
    /// Player disconnected — despawn their lord entity.
    DespawnLord { player_id: u64 },

    /// Send an ActionStatusMsg to a specific player via lightyear.
    SendActionStatus {
        player_id: u64,
        action_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
        status: ActionStatusEnum,
        action_type: ActionTypeEnum,
        completion_time: u64,
        action_name: Option<String>,
        unit_ids: Vec<u64>,
        field: Option<GridCell>,
    },
    /// Send an ActionErrorMsg to a specific player via lightyear.
    SendActionError { player_id: u64, reason: String },
    SendUnitsGone { player_id: u64, unit_ids: Vec<u64> },
    SendPeople { player_id: u64, people: PeopleMsg },
    SendForecast { player_id: u64, forecast: ForecastMsg },
    SendOrderQuestion { player_id: u64, refused: bool, lines: Vec<String> },

    /// A non-lord unit started moving — spawn a temporary replicated entity.
    SpawnMovingUnit {
        player_id: u64,
        unit_id: u64,
        chunk: TerrainChunkId,
        cell: GridCell,
    },
    /// A non-lord unit finished moving — despawn the temporary entity.
    DespawnMovingUnit {
        unit_id: u64,
    },

    /// Send a UnitPositionUpdatedMsg to a specific player via lightyear.
    SendUnitPositionUpdated {
        player_id: u64,
        unit_id: u64,
        from_cell: GridCell,
        from_chunk: TerrainChunkId,
        to_cell: GridCell,
        to_chunk: TerrainChunkId,
    },

    /// Broadcast an ActionCompletedMsg to all clients via lightyear.
    BroadcastActionCompleted {
        action_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
        action_type: ActionTypeEnum,
    },

    /// All login data loaded from DB — send to client via lightyear Messages.
    SendLoginData {
        player_id: u64,
        player: shared::protocol::PlayerData,
        character: Option<shared::protocol::CharacterData>,
        lord: Option<shared::UnitData>,
        organization: Option<shared::OrganizationSummary>,
        game_data: shared::protocol::GameDataPayload,
    },

    // ── Exploration patches (incremental updates, remain on lightyear) ──

    SendExplorationPatch {
        player_id: u64,
        patch_x: i32,
        patch_y: i32,
        patch_width: i32,
        patch_height: i32,
        compressed_data: Vec<u8>,
    },

    SendWornBuildings {
        player_id: u64,
        buildings: Vec<shared::protocol::messages::WornBuilding>,
    },
    SendWildlife {
        player_id: u64,
        seen: shared::protocol::messages::WildlifeMsg,
    },
    SendFight {
        player_id: u64,
        fight: shared::protocol::combat::FightMsg,
    },
    SendBattle {
        player_id: u64,
        battle: shared::protocol::combat::BattleMsg,
    },
    SendStanding {
        player_id: u64,
        standing: shared::protocol::standing::StandingMsg,
    },
    SendExpansion {
        player_id: u64,
        expansion: shared::protocol::survey::ExpansionMsg,
    },
    SendTroops {
        player_id: u64,
        troops: shared::protocol::combat::TroopsMsg,
    },
    SendFlocks {
        player_id: u64,
        flocks: shared::protocol::messages::FlocksMsg,
    },
    SendInventoryData {
        player_id: u64,
        unit_id: u64,
        items: Vec<InventoryItemData>,
    },
    SendUnitProfessionChanged {
        player_id: u64,
        unit_id: u64,
        new_profession: ProfessionEnum,
        new_avatar_url: Option<String>,
    },
    SendUnitWorkStatusUpdate {
        player_id: u64,
        unit_id: u64,
        working_on_action_id: Option<u64>,
    },
    BroadcastRoadChunkSdfUpdate {
        terrain_name: String,
        chunk_id: TerrainChunkId,
        road_sdf_data: shared::RoadChunkSdfData,
    },
    /// What stands on a cell now, nothing if it was removed.
    BroadcastBuilding {
        cell: GridCell,
        building: Option<shared::BuildingData>,
    },
    BroadcastFields {
        fields: Vec<shared::farming::Field>,
    },
    BroadcastStreetsUpdate {
        chunk_id: TerrainChunkId,
        streets: Vec<shared::StreetData>,
    },
    BroadcastTerritoryContourUpdate {
        chunk_id: TerrainChunkId,
        contours: Vec<shared::protocol::TerritoryContourChunkData>,
    },
    BroadcastTerritoryBorderSdfUpdate {
        chunk_id: TerrainChunkId,
        border_sdf_data_list: Vec<shared::TerritoryBorderChunkSdfData>,
    },
    SendTerritoryBorderCells {
        player_id: u64,
        organization_id: u64,
        border_cells: Vec<GridCell>,
    },
    SendPopulationChanged {
        player_id: u64,
        organization_id: u64,
        new_population: i32,
        named_unit_count: i32,
        population_capacity: i32,
        immigrant: Option<shared::UnitData>,
    },
    SendDomain {
        player_id: u64,
        domain: DomainMsg,
    },
    SendHamletFounded {
        player_id: u64,
        organization_id: u64,
        name: String,
        headquarters: GridCell,
        territory_cells: Vec<GridCell>,
    },
    SendHamletFoundError {
        player_id: u64,
        reason: String,
    },
    SendOrganizationAtCell {
        player_id: u64,
        cell: GridCell,
        organization: Option<shared::OrganizationSummary>,
    },
    SendUnitSlotUpdated {
        player_id: u64,
        unit_id: u64,
        cell: GridCell,
        slot_position: Option<shared::SlotPosition>,
    },
    SendDebugOrganizationCreated {
        player_id: u64,
        organization_id: u64,
        name: String,
    },
    SendDebugOrganizationDeleted {
        player_id: u64,
        organization_id: u64,
    },
    SendDebugUnitSpawned {
        player_id: u64,
        unit_data: shared::UnitData,
    },
    SendDebugError {
        player_id: u64,
        reason: String,
    },

    // ── Lord lifecycle / remaining responses (#138) ──

    SendLordCreated {
        player_id: u64,
        unit_data: shared::UnitData,
    },
    SendLordCreateError {
        player_id: u64,
        reason: String,
    },

    // ── Destroy / Liquidate (#216) ──

    SendBuildingDestroyed {
        player_id: u64,
        cell: GridCell,
        building_id: u64,
        new_population: i32,
        population_capacity: i32,
    },
    SendOrganizationLiquidated {
        player_id: u64,
        organization_id: u64,
        affected_chunks: Vec<shared::TerrainChunkId>,
    },
}

// ─── Bevy → tokio: action requests ─────────────────────────────────

/// An action RPC from a lightyear client, forwarded to tokio for DB processing.
pub enum ActionRequest {
    MoveUnit {
        player_id: u64,
        unit_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
    },
    BuildBuilding {
        player_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
        building_type: BuildingTypeEnum,
    },
    BuildRoad {
        player_id: u64,
        start_cell: GridCell,
        end_cell: GridCell,
    },
    HarvestResource {
        player_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
        resource_specific_type: ResourceSpecificTypeEnum,
        unit_ids: Vec<u64>,
        manner: Manner,
    },
    CraftResource {
        player_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
        recipe_id: String,
        quantity: u32,
        pace: Pace,
        least: f64,
        unit_ids: Vec<u64>,
        manner: Manner,
    },
    TrainUnit {
        player_id: u64,
        unit_id: u64,
        chunk_id: TerrainChunkId,
        cell: GridCell,
        target_profession: ProfessionEnum,
        manner: Manner,
    },
    Explore {
        player_id: u64,
        cell: GridCell,
        radius: i32,
    },
    /// Load all login data for a newly connected player.
    LoadPlayerData {
        player_id: u64,
    },

    /// Their link is gone.
    PlayerLeft {
        player_id: u64,
    },

    /// How these people are, or everyone of theirs when nobody is named.
    ShowPeople {
        player_id: u64,
        unit_ids: Vec<u64>,
    },
    /// What an order would give.
    Forecast {
        player_id: u64,
        asked: RequestForecastMsg,
    },
    LoadInventory {
        player_id: u64,
        unit_id: u64,
    },
    LoadOrganizationAtCell {
        player_id: u64,
        cell: GridCell,
    },

    // ── Remaining commands migrated from tungstenite (#138) ──

    CreateLord {
        player_id: u64,
        first_name: String,
        gender: String,
        portrait_layers: String,
    },
    FoundHamlet {
        player_id: u64,
    },
    MoveUnitToSlot {
        player_id: u64,
        unit_id: u64,
        cell: GridCell,
        from_slot: shared::SlotPosition,
        to_slot: shared::SlotPosition,
    },
    AssignUnitToSlot {
        player_id: u64,
        unit_id: u64,
        cell: GridCell,
        slot: shared::SlotPosition,
    },
    DebugCreateOrganization {
        player_id: u64,
        name: String,
        organization_type: shared::OrganizationType,
        cell: GridCell,
        parent_organization_id: Option<u64>,
    },
    DebugDeleteOrganization {
        player_id: u64,
        organization_id: u64,
    },
    DebugSpawnUnit {
        player_id: u64,
        cell: GridCell,
    },
    DestroyBuilding {
        player_id: u64,
        cell: GridCell,
    },
    LiquidateOrganization {
        player_id: u64,
    },
    DebugSpeed {
        factor: u64,
    },
    TendFields {
        player_id: u64,
        asked: TendFieldsMsg,
    },
    Protect {
        player_id: u64,
        asked: ProtectMsg,
    },
    SetStance {
        player_id: u64,
        asked: shared::protocol::combat::SetStanceMsg,
    },
    LookAtStanding {
        player_id: u64,
    },
    /// People go and guard the parcels.
    Guard {
        player_id: u64,
        asked: shared::protocol::standing::GuardLandMsg,
    },
    Survey {
        player_id: u64,
        asked: shared::protocol::survey::SurveyMsg,
    },
    SetTroop {
        player_id: u64,
        asked: shared::protocol::combat::SetTroopMsg,
    },
    /// The lord of a player defies the one of another.
    Challenge {
        player_id: u64,
        asked: shared::protocol::combat::ChallengeMsg,
    },
    SetRotation {
        player_id: u64,
        asked: SetRotationMsg,
    },
    EraseStreet {
        player_id: u64,
        asked: EraseStreetMsg,
    },
    PaintFields {
        player_id: u64,
        asked: PaintFieldsMsg,
    },
    SetUpkeep {
        player_id: u64,
        rule: shared::UpkeepRule,
    },
    EquipItem {
        player_id: u64,
        asked: EquipItemMsg,
    },
    StopWork {
        player_id: u64,
        action_id: u64,
    },
    DebugFinish {
        player_id: u64,
        action_id: u64,
    },
}

// ─── Bridge resource (Bevy side) ────────────────────────────────────

#[derive(bevy::prelude::Resource)]
pub struct NetworkBridge {
    /// tokio → Bevy: bridge events (spawn, despawn, position updates, action responses)
    rx: std::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<BridgeEvent>>,
    /// Bevy → tokio: action requests pushed by Bevy systems when lightyear messages arrive
    action_tx: tokio::sync::mpsc::UnboundedSender<ActionRequest>,
    /// The choices in the fights, apart: an order that takes long must not make anyone lose a turn.
    fight_tx: tokio::sync::mpsc::UnboundedSender<(u64, FightChoiceMsg)>,
}

impl NetworkBridge {
    /// Max bridge events processed per Bevy tick (50ms at 20Hz).
    /// Prevents frame spikes when many events accumulate.
    const MAX_EVENTS_PER_TICK: usize = 128;

    /// Non-blocking drain of pending bridge events, capped per tick.
    pub fn drain(&self) -> Vec<BridgeEvent> {
        let Ok(mut rx) = self.rx.try_lock() else {
            return vec![];
        };
        let mut events = Vec::with_capacity(Self::MAX_EVENTS_PER_TICK);
        while events.len() < Self::MAX_EVENTS_PER_TICK {
            match rx.try_recv() {
                Ok(event) => events.push(event),
                Err(_) => break,
            }
        }
        events
    }

    pub fn send_choice(&self, player_id: u64, choice: FightChoiceMsg) {
        let _ = self.fight_tx.send((player_id, choice));
    }

    /// Push an action request to the tokio handler.
    /// Called by Bevy systems when they receive a lightyear Message.
    pub fn send_action(&self, request: ActionRequest) {
        if self.action_tx.send(request).is_err() {
            tracing::warn!("Action request channel closed — request lost");
        }
    }
}

// ─── Bridge sender (tokio side) ─────────────────────────────────────

#[derive(Clone)]
pub struct BridgeSender {
    tx: tokio::sync::mpsc::UnboundedSender<BridgeEvent>,
}

impl BridgeSender {
    pub fn send(&self, event: BridgeEvent) {
        if self.tx.send(event).is_err() {
            tracing::warn!("NetworkBridge receiver dropped — event lost");
        }
    }
}

/// Receiver for action requests — lives in the tokio action handler task.
pub struct ActionRequestReceiver {
    pub rx: tokio::sync::mpsc::UnboundedReceiver<ActionRequest>,
    pub choices: tokio::sync::mpsc::UnboundedReceiver<(u64, FightChoiceMsg)>,
}

// ─── Bridge creation ────────────────────────────────────────────────

/// Create the full bridge. Returns:
/// - `NetworkBridge`: Bevy resource
/// - `BridgeSender`: cloned into tungstenite handlers and ActionProcessor
/// - `ActionRequestReceiver`: consumed by the tokio action handler task
pub fn create_bridge() -> (NetworkBridge, BridgeSender, ActionRequestReceiver) {
    let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
    let (action_tx, action_rx) = tokio::sync::mpsc::unbounded_channel();
    let (fight_tx, choices) = tokio::sync::mpsc::unbounded_channel();

    (
        NetworkBridge {
            rx: std::sync::Mutex::new(event_rx),
            action_tx,
            fight_tx,
        },
        BridgeSender { tx: event_tx },
        ActionRequestReceiver { rx: action_rx, choices },
    )
}