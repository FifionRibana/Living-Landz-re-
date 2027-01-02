use bevy::prelude::*;
use bevy::tasks::IoTaskPool;
use bevy::tasks::block_on;
use lightyear::prelude::client::*;
use lightyear::prelude::*;
use shared::TerrainChunkId;
use shared::grid::GridCell;
use shared::protocol::channels::ReliableGameChannel;
use shared::protocol::messages::HamletFoundErrorMsg;

use crate::networking::client::auth_task::AuthTask;
use crate::networking::client::http_client::{
    HttpBulkClient, HttpGlobalReceiver, HttpGlobalResult, HttpGlobalSender, HttpTerrainReceiver,
    HttpTerrainSender,
};

/// The world/map name the client fetches globals + chunks for. Configurable via
/// the `WORLD_NAME` env var (default `"Gaulyia"`) so the client can be pointed at
/// a Ymir map (e.g. `seed42_2048`) to match the server's `--map=`.
pub(crate) fn world_name() -> String {
    std::env::var("WORLD_NAME").unwrap_or_else(|_| "Gaulyia".to_string())
}
use crate::state::resources::{
    ActionTracker, ConnectionStatus, CurrentOrganization, GameDataCache, InventoryCache,
    Domain, NotificationState, PlayerInfo, TrackedAction, UnitsCache, UnitsDataCache, Flocks, Wildlife, WorldCache,
};
use crate::states::AppState;
use shared::protocol::components::{LordPosition, MovingUnitId, MovingUnitPosition, OwnedByPlayer};
use shared::protocol::messages::{
    ActionBuildBuildingMsg, ActionBuildRoadMsg, ActionCompletedMsg, ActionCraftResourceMsg,
    ActionErrorMsg, OrderQuestionMsg, UnitsGoneMsg, ActionExploreMsg, ActionHarvestResourceMsg, ActionMoveUnitMsg, ActionStatusMsg,
    ActionTrainUnitMsg, AssignUnitToSlotMsg, BuildingDestroyedMsg, CreateLordMsg,
    DebugCreateOrganizationMsg, DebugDeleteOrganizationMsg, DebugErrorMsg,
    DebugOrganizationCreatedMsg, DebugOrganizationDeletedMsg, DebugSpawnUnitMsg,
    DebugUnitSpawnedMsg, DestroyBuildingMsg, ExplorationPatchMsg, FoundHamletMsg, GameDataMsg,
    HamletFoundedMsg, InventoryDataMsg, DebugTimeMsg, EquipItemMsg, SetUpkeepMsg, WornBuildingsMsg, WildlifeMsg, FlocksMsg, ProtectMsg, StopWorkMsg, LiquidateOrganizationMsg,
    LoginSuccessMsg, LordCreateErrorMsg, LordCreatedMsg, LordDataMsg, MoveUnitToSlotMsg,
    OrganizationAtCellMsg, OrganizationLiquidatedMsg, PlayerOrganizationDataMsg,
    PopulationChangedMsg, RequestInventoryMsg, RequestOrganizationAtCellMsg,
    RoadChunkSdfUpdateMsg, BuildingUpdateMsg, StreetsUpdateMsg, FieldsUpdateMsg, DomainMsg, EraseStreetMsg, PaintFieldsMsg, SetRotationMsg, TendFieldsMsg, TerrainChunkDataMsg, TerritoryBorderSdfUpdateMsg,
    TerritoryContourUpdateMsg, UnitPositionUpdatedMsg, UnitProfessionChangedMsg,
    UnitSlotUpdatedMsg, UnitWorkStatusUpdateMsg,
};

/// Bevy Message: UI systems write this, lightyear send system reads it.
#[derive(Message, Clone)]
pub struct SendActionMoveUnit {
    pub unit_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
}

#[derive(Message, Clone)]
pub struct SendActionBuildBuilding {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub building_type: shared::BuildingTypeEnum,
}

#[derive(Message, Clone)]
pub struct SendActionBuildRoad {
    pub start_cell: GridCell,
    pub end_cell: GridCell,
}

#[derive(Message, Clone)]
pub struct SendActionHarvestResource {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub resource_specific_type: shared::ResourceSpecificTypeEnum,
    pub unit_ids: Vec<u64>,
    pub manner: shared::Manner,
}

#[derive(Message, Clone)]
pub struct SendActionCraftResource {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub recipe_id: String,
    pub quantity: u32,
    pub pace: shared::goods::Pace,
    pub least: f64,
    pub unit_ids: Vec<u64>,
    pub manner: shared::Manner,
}

#[derive(Message, Clone)]
pub struct SendActionTrainUnit {
    pub unit_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub target_profession: shared::ProfessionEnum,
    pub manner: shared::Manner,
}

#[derive(Message, Clone)]
pub struct SendActionExplore {
    pub cell: GridCell,
    pub radius: i32,
}

#[derive(Message, Clone)]
pub struct SendRequestInventory {
    pub unit_id: u64,
}

#[derive(Message, Clone)]
pub struct SendRequestOrganizationAtCell {
    pub cell: GridCell,
}

#[derive(Resource, Default)]
pub struct TerritoryDebugCells(pub Vec<GridCell>);

// ─── Remaining command Bevy Messages (#138) ─────────────────────────

#[derive(Message, Clone)]
pub struct SendCreateLord {
    pub first_name: String,
    pub gender: String,
    pub portrait_layers: String,
}

#[derive(Message, Clone)]
pub struct SendFoundHamlet;

#[derive(Message, Clone)]
pub struct SendDestroyBuilding {
    pub cell: GridCell,
}

#[derive(Message, Clone)]
pub struct SendLiquidateOrganization;

#[derive(Message, Clone)]
pub struct SendDebugTime(pub DebugTimeMsg);

#[derive(Message, Clone)]
pub struct SendStopWork(pub u64);

#[derive(Message, Clone)]
pub struct SendEquipItem(pub EquipItemMsg);

#[derive(Message, Clone)]
pub struct SendPaintFields(pub PaintFieldsMsg);

#[derive(Message)]
pub struct SendEraseStreet(pub EraseStreetMsg);

#[derive(Message, Clone)]
pub struct SendTendFields(pub TendFieldsMsg);

#[derive(Message, Clone)]
pub struct SendSetRotation(pub SetRotationMsg);

#[derive(Message, Clone)]
pub struct SendProtect(pub ProtectMsg);

#[derive(Message, Clone)]
pub struct SendFightChoice(pub shared::protocol::combat::FightChoiceMsg);

#[derive(Message, Clone)]
pub struct SendStance(pub shared::protocol::combat::SetStanceMsg);

/// Our lord defies the one of another player.
#[derive(Message, Debug, Clone)]
pub struct SendChallenge(pub shared::protocol::combat::ChallengeMsg);

#[derive(Message, Clone)]
pub struct SendTroop(pub shared::protocol::combat::SetTroopMsg);

#[derive(Message, Clone)]
pub struct SendGuardLand(pub shared::protocol::standing::GuardLandMsg);

/// Tell us again what the domain is worth.
#[derive(Message, Clone)]
pub struct SendLookAtStanding;

#[derive(Message, Clone)]
pub struct SendSurvey(pub shared::protocol::survey::SurveyMsg);

#[derive(Message, Clone)]
pub struct SendSetUpkeep(pub shared::UpkeepRule);

#[derive(Message, Clone)]
pub struct SendMoveUnitToSlot {
    pub unit_id: u64,
    pub cell: GridCell,
    pub from_slot: shared::SlotPosition,
    pub to_slot: shared::SlotPosition,
}

#[derive(Message, Clone)]
pub struct SendAssignUnitToSlot {
    pub unit_id: u64,
    pub cell: GridCell,
    pub slot: shared::SlotPosition,
}

#[derive(Message, Clone)]
pub struct SendDebugCreateOrganization {
    pub name: String,
    pub organization_type: shared::OrganizationType,
    pub cell: GridCell,
    pub parent_organization_id: Option<u64>,
}

#[derive(Message, Clone)]
pub struct SendDebugDeleteOrganization {
    pub organization_id: u64,
}

#[derive(Message, Clone)]
pub struct SendDebugSpawnUnit {
    pub cell: GridCell,
}

pub struct GameClientPlugin;

impl Plugin for GameClientPlugin {
    fn build(&self, app: &mut App) {
        // HTTP bulk channels
        let (terrain_tx, terrain_rx) = std::sync::mpsc::channel();
        let (global_tx, global_rx) = std::sync::mpsc::channel();

        app.init_resource::<AuthTask>()
            .init_resource::<PendingTerrainChunks>()
            .insert_resource(HttpBulkClient::new())
            .insert_resource(HttpTerrainSender { tx: terrain_tx })
            .insert_resource(HttpTerrainReceiver::new(terrain_rx))
            .insert_resource(HttpGlobalSender { tx: global_tx })
            .insert_resource(HttpGlobalReceiver::new(global_rx))
            .init_resource::<TerritoryDebugCells>()
            .init_resource::<Domain>()
            .add_systems(
                Update,
                (
                    poll_auth_task,
                    receive_login_success,
                    receive_lord_data,
                    receive_organization_data,
                    receive_game_data,
                    receive_wildlife,
                    receive_domain,
                ),
            )
            .add_systems(
                Update,
                (
                    handle_connection_events,
                    handle_lord_replication,
                    handle_moving_unit_replication,
                    receive_action_status,
                    (receive_action_error, receive_order_question, receive_units_gone),
                    receive_unit_position_updated,
                    receive_action_completed,
                )
                    .run_if(in_state(AppState::InGame)),
            );

        app.add_message::<SendActionMoveUnit>()
            .add_message::<SendActionBuildBuilding>()
            .add_message::<SendActionBuildRoad>()
            .add_message::<SendActionHarvestResource>()
            .add_message::<SendActionCraftResource>()
            .add_message::<SendActionTrainUnit>()
            .add_message::<SendActionExplore>()
            .add_message::<SendRequestInventory>()
            .add_message::<SendRequestOrganizationAtCell>()
            .add_message::<SendCreateLord>()
            .add_message::<SendFoundHamlet>()
            .add_message::<SendDestroyBuilding>()
            .add_message::<SendLiquidateOrganization>()
            .add_message::<SendDebugTime>()
            .add_message::<SendStopWork>()
            .add_message::<SendEquipItem>()
            .add_message::<SendSetUpkeep>()
            .add_message::<SendProtect>()
            .add_message::<SendFightChoice>()
            .add_message::<SendStance>()
            .add_message::<SendChallenge>()
            .add_message::<SendTroop>()
            .add_message::<SendSurvey>()
            .add_message::<SendGuardLand>()
            .add_message::<SendLookAtStanding>()
            .add_message::<SendPaintFields>()
            .add_message::<SendEraseStreet>()
            .add_message::<SendTendFields>()
            .add_message::<SendSetRotation>()
            .add_message::<SendMoveUnitToSlot>()
            .add_message::<SendAssignUnitToSlot>()
            .add_message::<SendDebugCreateOrganization>()
            .add_message::<SendDebugDeleteOrganization>()
            .add_message::<SendDebugSpawnUnit>()
            .add_systems(
                Update,
                (
                    send_pending_move_actions,
                    send_pending_build_building_actions,
                    send_pending_build_road_actions,
                    send_pending_harvest_resource_actions,
                    send_pending_craft_resource_actions,
                    send_pending_train_unit_actions,
                    send_pending_explore_actions,
                    send_inventory_requests,
                    send_organization_at_cell_requests,
                )
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                (
                    send_create_lord,
                    send_found_hamlet,
                    send_move_unit_to_slot,
                    send_assign_unit_to_slot,
                    send_debug_create_organization,
                    send_debug_delete_organization,
                    send_debug_spawn_unit,
                    send_destroy_building,
                    (send_liquidate_organization, send_debug_time, send_stop_work, send_equip_item, send_set_upkeep, send_protect, send_fight, (send_paint_fields, send_erase_street), (send_farm_orders, send_land_orders)),
                    receive_lord_created,
                    receive_lord_create_error,
                ),
            );

        // Bulk data + event receivers (run in InGame — world resources must exist)
        app.add_systems(
            Update,
            (
                process_pending_terrain_chunks,
                poll_http_terrain_results,
                poll_http_global_results,
                receive_exploration_patch,
                receive_inventory_data,
                receive_worn_buildings,
            )
                .run_if(in_state(AppState::InGame)),
        );
        app.add_systems(
            Update,
            (
                receive_unit_profession_changed,
                receive_unit_work_status_update,
                (receive_road_chunk_sdf_update, receive_streets_update, receive_building_update, receive_fields_update),
                receive_territory_contour_update,
                receive_territory_border_sdf_update,
                receive_hamlet_founded,
                receive_hamlet_found_error,
                receive_population_changed,
                receive_organization_at_cell,
                receive_unit_slot_updated,
                receive_debug_messages,
                receive_building_destroyed,
                receive_organization_liquidated,
            )
                .run_if(in_state(AppState::InGame)),
        );
    }
}

/// Poll the auth task. When the HTTP response arrives, decode the ConnectToken
/// and initiate the lightyear connection.
fn poll_auth_task(
    mut commands: Commands,
    mut auth_task: ResMut<AuthTask>,
    mut connection: ResMut<ConnectionStatus>,
    left: Query<Entity, With<Client>>,
) {
    let Some(ref task) = auth_task.task else {
        return;
    };

    if !task.is_finished() {
        return;
    }

    // Task finished — take it out and get the result
    let task = auth_task.task.take().unwrap();
    let result = block_on(task);

    match result {
        Ok(auth_result) => {
            let player_id = auth_result.player_id;
            connection.player_id = Some(player_id);

            let server_addr: std::net::SocketAddr = std::env::var("LIGHTYEAR_SERVER")
                .unwrap_or_else(|_| "127.0.0.1:5000".to_string())
                .parse()
                .unwrap();

            // The connection of the account that just left.
            for client in &left {
                commands.entity(client).despawn();
            }

            let client = commands
                .spawn((
                    Client::default(),
                    LocalAddr("127.0.0.1:0".parse().unwrap()),
                    PeerAddr(server_addr),
                    Link::new(None),
                    ReplicationReceiver::default(),
                    NetcodeClient::new(
                        Authentication::Token(auth_result.connect_token),
                        NetcodeConfig::default(),
                    )
                    .unwrap(),
                    UdpIo::default(),
                ))
                .id();
            commands.trigger(Connect { entity: client });

            info!(
                "🔌 Lightyear connecting with ConnectToken for player_id={}",
                player_id
            );
        }
        Err(e) => {
            warn!("❌ Auth failed: {}", e);
        }
    }
}

/// Log lightyear connection events
fn handle_connection_events(
    clients: Query<(Entity, &Client, Option<&Connected>), Changed<Client>>,
) {
    for (entity, _client, connected) in clients.iter() {
        if connected.is_some() {
            info!("✓ Lightyear connected (entity {:?})", entity);
        }
    }
}

/// React to lord position changes replicated from server.
/// Later this will update the client's WorldCache and camera.
fn handle_lord_replication(
    lords: Query<(&OwnedByPlayer, &LordPosition), Changed<LordPosition>>,
    mut player_info: ResMut<PlayerInfo>,
    mut units_cache: Option<ResMut<UnitsCache>>,
    mut units_data_cache: Option<ResMut<UnitsDataCache>>,
) {
    for (owner, pos) in lords.iter() {
        let Some(ref mut lord) = player_info.lord else {
            continue;
        };

        // Only process our own lord
        if lord.player_id != Some(owner.0) {
            continue;
        }

        let new_cell = shared::grid::GridCell {
            q: pos.cell_q,
            r: pos.cell_r,
        };
        let new_chunk = shared::TerrainChunkId {
            x: pos.chunk_x,
            y: pos.chunk_y,
        };

        // Skip if position hasn't actually changed (initial replication = same as login)
        if lord.current_cell == new_cell && lord.current_chunk == new_chunk {
            continue;
        }

        let unit_id = lord.id;
        let old_cell = lord.current_cell;

        info!(
            "📍 Lord {} moved ({},{}) → ({},{}) via lightyear",
            unit_id, old_cell.q, old_cell.r, new_cell.q, new_cell.r
        );

        // 1. Update PlayerInfo lord position
        lord.current_cell = new_cell;
        lord.current_chunk = new_chunk;

        // 2. Update UnitsCache (cell → unit_id mapping for rendering)
        if let Some(ref mut cache) = units_cache {
            cache.remove_unit(unit_id);
            cache.add_unit(new_cell, unit_id);
        }

        // 3. Update UnitsDataCache (full unit data)
        if let Some(ref mut data_cache) = units_data_cache
            && let Some(unit) = data_cache.get_unit_mut(unit_id)
        {
            unit.current_cell = new_cell;
            unit.current_chunk = new_chunk;
        }
    }
}

/// Log when a moving unit appears or changes position via lightyear replication.
fn handle_moving_unit_replication(
    units: Query<(&MovingUnitId, &MovingUnitPosition, &OwnedByPlayer), Changed<MovingUnitPosition>>,
) {
    for (unit_id, pos, owner) in units.iter() {
        info!(
            "🚶 Moving unit {} (owner {}) at chunk ({},{}) cell ({},{})",
            unit_id.0, owner.0, pos.chunk_x, pos.chunk_y, pos.cell_q, pos.cell_r
        );
    }
}

/// Receive ActionStatusMsg from server via lightyear.
fn receive_action_status(
    mut receivers: Query<&mut MessageReceiver<ActionStatusMsg>>,
    mut action_tracker: Option<ResMut<ActionTracker>>,
    mut notifications: ResMut<NotificationState>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "📨 Action {} status: {:?} (via lightyear)",
                msg.action_id, msg.status
            );

            if let Some(ref mut tracker) = action_tracker {
                if msg.status == shared::ActionStatusEnum::Cancelled {
                    tracker.remove_action(msg.action_id);
                    continue;
                }
                let current_time = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs();

                let start_time = tracker
                    .get_action(msg.action_id)
                    .map(|a| a.start_time)
                    .unwrap_or(current_time);

                tracker.update_action(TrackedAction {
                    action_id: msg.action_id,
                    player_id: msg.player_id,
                    chunk_id: msg.chunk_id,
                    cell: msg.cell,
                    action_type: msg.action_type,
                    status: msg.status,
                    start_time,
                    completion_time: msg.completion_time,
                    action_name: msg.action_name.clone(),
                    unit_ids: msg.unit_ids.clone(),
                    field: msg.field,
                });

                // A work repeats by itself: only its end is worth a word, and the server says why.
                if msg.action_type.is_work() {
                    continue;
                }
                match msg.status {
                    shared::ActionStatusEnum::Pending => {
                        notifications
                            .push_info(format!("{} en attente...", msg.action_type.to_name()));
                    }
                    shared::ActionStatusEnum::InProgress => {
                        notifications.push_info(format!("{} en cours", msg.action_type.to_name()));
                    }
                    shared::ActionStatusEnum::Failed => {
                        notifications.push_error(format!("{} échouée", msg.action_type.to_name()));
                    }
                    _ => {}
                }
            }
        }
    }
}

/// People who left for good: nobody can choose them any more.
fn receive_units_gone(
    mut receivers: Query<&mut MessageReceiver<UnitsGoneMsg>>,
    mut places: Option<ResMut<UnitsCache>>,
    mut people: Option<ResMut<UnitsDataCache>>,
    mut chosen: ResMut<crate::ui::resources::UnitSelectionState>,
) {
    for mut receiver in receivers.iter_mut() {
        for id in receiver.receive().flat_map(|msg| msg.unit_ids) {
            if let Some(places) = &mut places {
                places.remove_unit(id);
            }
            if let Some(people) = &mut people {
                people.remove_unit(id);
            }
            if chosen.is_selected(id) {
                chosen.toggle(id);
            }
        }
    }
}

/// The people given an order are tired, or refuse it.
fn receive_order_question(
    mut receivers: Query<&mut MessageReceiver<OrderQuestionMsg>>,
    mut question: ResMut<crate::ui::screens::question::Question>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            question.asked = Some(msg);
        }
    }
}

/// Receive ActionErrorMsg from server via lightyear.
fn receive_action_error(
    mut receivers: Query<&mut MessageReceiver<ActionErrorMsg>>,
    mut notifications: ResMut<NotificationState>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            warn!("❌ Action error (via lightyear): {}", msg.reason);
            notifications.push_error(msg.reason.clone());
        }
    }
}

/// Receive UnitPositionUpdatedMsg from server via lightyear (non-lord units).
fn receive_unit_position_updated(
    mut receivers: Query<&mut MessageReceiver<UnitPositionUpdatedMsg>>,
    mut units_cache: Option<ResMut<UnitsCache>>,
    mut units_data_cache: Option<ResMut<UnitsDataCache>>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "📨 Unit {} moved ({},{}) → ({},{}) (via lightyear)",
                msg.unit_id, msg.from_cell.q, msg.from_cell.r, msg.to_cell.q, msg.to_cell.r
            );

            // Update UnitsCache (cell → unit_id mapping for rendering)
            if let Some(ref mut cache) = units_cache {
                cache.remove_unit(msg.unit_id);
                cache.add_unit(msg.to_cell, msg.unit_id);
            }

            // Update UnitsDataCache (full unit data)
            if let Some(ref mut data_cache) = units_data_cache
                && let Some(unit) = data_cache.get_unit_mut(msg.unit_id)
            {
                unit.current_cell = msg.to_cell;
                unit.current_chunk = msg.to_chunk;
            }
        }
    }
}

/// Receive ActionCompletedMsg from server via lightyear.
/// Triggers a chunk data refresh via HTTP so the client sees new buildings/roads/etc.
fn receive_action_completed(
    mut receivers: Query<&mut MessageReceiver<ActionCompletedMsg>>,
    mut notifications: ResMut<NotificationState>,
    http_client: Res<HttpBulkClient>,
    http_sender: Res<HttpTerrainSender>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "📨 Action {} completed at chunk ({},{}) cell ({},{}) (via lightyear)",
                msg.action_id, msg.chunk_id.x, msg.chunk_id.y, msg.cell.q, msg.cell.r
            );

            notifications.push_success(format!("{} terminée !", msg.action_type.to_name()));

            // Request chunk data refresh via HTTP so the client sees the result
            let sender = http_sender.clone();
            let client = http_client.client.clone();
            let base_url = http_client.base_url.clone();
            let chunk_id = msg.chunk_id;
            let world = world_name();

            IoTaskPool::get()
                .spawn(async_compat::Compat::new(async move {
                    let body = serde_json::json!({
                        "terrain_name": world,
                        "chunk_ids": [[chunk_id.x, chunk_id.y]],
                    });
                    match client.post(format!("{}/api/terrain/chunks", base_url))
                        .json(&body)
                        .send()
                        .await
                    {
                        Ok(response) => match response.bytes().await {
                            Ok(bytes) => {
                                match crate::networking::client::http_client::parse_terrain_response_pub(&bytes) {
                                    Ok(parsed) => { let _ = sender.tx.send(parsed); }
                                    Err(e) => bevy::log::error!("HTTP terrain parse error: {}", e),
                                }
                            }
                            Err(e) => bevy::log::error!("HTTP terrain response error: {}", e),
                        },
                        Err(e) => bevy::log::error!("HTTP terrain request error: {}", e),
                    }
                })).detach();
        }
    }
}

// ─── Post-login data receivers ───────────────────────────────────────

/// Receive LoginSuccessMsg from server via lightyear.
fn receive_login_success(
    mut receivers: Query<&mut MessageReceiver<LoginSuccessMsg>>,
    mut connection: ResMut<ConnectionStatus>,
    mut player_info: ResMut<PlayerInfo>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Login successful via lightyear, player ID: {}",
                msg.player.id
            );
            connection.logged_in = true;
            connection.player_id = Some(msg.player.id as u64);
            player_info.temp_player_name = Some(msg.player.family_name.clone());

            if let Some(ref char_data) = msg.character {
                let character_name = if let Some(ref nickname) = char_data.nickname {
                    format!(
                        "{} \"{}\" {}",
                        char_data.first_name, nickname, char_data.family_name
                    )
                } else {
                    format!("{} {}", char_data.first_name, char_data.family_name)
                };
                player_info.temp_character_name = Some(character_name);
            }
        }
    }
}

/// Receive LordDataMsg from server via lightyear.
/// Transitions to InGame if lord exists, or CharacterCreation if not.
/// When entering InGame, spawns HTTP fetches for global bulk data (ocean, lake, terrain-global, exploration).
fn receive_lord_data(
    mut receivers: Query<&mut MessageReceiver<LordDataMsg>>,
    mut player_info: ResMut<PlayerInfo>,
    mut next_app_state: ResMut<NextState<AppState>>,
    mut inventory_events: MessageWriter<SendRequestInventory>,
    http_client: Res<HttpBulkClient>,
    global_sender: Res<HttpGlobalSender>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            if let Some(lord_data) = msg.lord {
                info!(
                    "✓ Lord loaded via lightyear: {} at ({},{})",
                    lord_data.full_name(),
                    lord_data.current_cell.q,
                    lord_data.current_cell.r
                );

                // Request inventory for the lord via lightyear
                inventory_events.write(SendRequestInventory {
                    unit_id: lord_data.id,
                });

                player_info.set_lord(lord_data);
                next_app_state.set(AppState::InGame);

                // Spawn HTTP fetches for global bulk data in parallel
                let client = http_client.clone();
                let sender = global_sender.clone();
                let world = world_name();
                IoTaskPool::get()
                    .spawn(async_compat::Compat::new(async move {
                        let (ocean, lake, terrain_global, exploration) = futures::future::join4(
                            client.fetch_ocean(&world),
                            client.fetch_lake(&world),
                            client.fetch_terrain_global(&world),
                            client.fetch_exploration(&world),
                        )
                        .await;

                        if let Ok(data) = ocean {
                            let _ = sender.tx.send(HttpGlobalResult::Ocean(data));
                        } else if let Err(e) = ocean {
                            bevy::log::error!("HTTP ocean fetch failed: {}", e);
                        }
                        if let Ok(data) = lake {
                            let _ = sender.tx.send(HttpGlobalResult::Lake(data));
                        } else if let Err(e) = lake {
                            bevy::log::error!("HTTP lake fetch failed: {}", e);
                        }
                        if let Ok(data) = terrain_global {
                            let _ = sender.tx.send(HttpGlobalResult::TerrainGlobal(data));
                        } else if let Err(e) = terrain_global {
                            bevy::log::error!("HTTP terrain-global fetch failed: {}", e);
                        }
                        if let Ok(data) = exploration {
                            let _ = sender.tx.send(HttpGlobalResult::Exploration(data));
                        } else if let Err(e) = exploration {
                            bevy::log::error!("HTTP exploration fetch failed: {}", e);
                        }
                    }))
                    .detach();
            } else {
                info!("No lord — entering character creation (via lightyear)");
                next_app_state.set(AppState::CharacterCreation);
            }
        }
    }
}

/// Receive PlayerOrganizationDataMsg from server via lightyear.
fn receive_organization_data(
    mut receivers: Query<&mut MessageReceiver<PlayerOrganizationDataMsg>>,
    mut player_info: ResMut<PlayerInfo>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            if let Some(ref org) = msg.organization {
                info!(
                    "✓ Organization loaded via lightyear: {} (ID: {})",
                    org.name, org.id
                );
            }
            player_info.organization = msg.organization;
        }
    }
}

/// Receive GameDataMsg from server via lightyear.
fn receive_game_data(
    mut receivers: Query<&mut MessageReceiver<GameDataMsg>>,
    mut game_data_cache: ResMut<GameDataCache>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Game data loaded via lightyear: {} items, {} recipes",
                msg.payload.items.len(),
                msg.payload.recipes.len()
            );
            game_data_cache.load_from_payload(msg.payload);
        }
    }
}

// ─── Action send systems ─────────────────────────────────────────────

fn send_pending_move_actions(
    mut events: MessageReader<SendActionMoveUnit>,
    mut senders: Query<&mut MessageSender<ActionMoveUnitMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionMoveUnitMsg {
                unit_id: event.unit_id,
                chunk_id: event.chunk_id,
                cell: event.cell,
            });
            info!(
                "📤 Sent ActionMoveUnit via lightyear for unit {}",
                event.unit_id
            );
        }
    }
}

fn send_pending_build_building_actions(
    mut events: MessageReader<SendActionBuildBuilding>,
    mut senders: Query<&mut MessageSender<ActionBuildBuildingMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionBuildBuildingMsg {
                chunk_id: event.chunk_id,
                cell: event.cell,
                building_type: event.building_type,
            });
            info!("📤 Sent ActionBuildBuilding via lightyear");
        }
    }
}

fn send_pending_build_road_actions(
    mut events: MessageReader<SendActionBuildRoad>,
    mut senders: Query<&mut MessageSender<ActionBuildRoadMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionBuildRoadMsg {
                start_cell: event.start_cell,
                end_cell: event.end_cell,
            });
            info!("📤 Sent ActionBuildRoad via lightyear");
        }
    }
}

fn send_pending_harvest_resource_actions(
    mut events: MessageReader<SendActionHarvestResource>,
    mut senders: Query<&mut MessageSender<ActionHarvestResourceMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionHarvestResourceMsg {
                chunk_id: event.chunk_id,
                cell: event.cell,
                resource_specific_type: event.resource_specific_type,
                unit_ids: event.unit_ids.clone(),
                manner: event.manner,
            });
            info!("📤 Sent ActionHarvestResource via lightyear");
        }
    }
}

fn send_pending_craft_resource_actions(
    mut events: MessageReader<SendActionCraftResource>,
    mut senders: Query<&mut MessageSender<ActionCraftResourceMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionCraftResourceMsg {
                chunk_id: event.chunk_id,
                cell: event.cell,
                recipe_id: event.recipe_id.clone(),
                quantity: event.quantity,
                pace: event.pace,
                least: event.least,
                unit_ids: event.unit_ids.clone(),
                manner: event.manner,
            });
            info!(
                "📤 Sent ActionCraftResource via lightyear: recipe '{}'",
                event.recipe_id
            );
        }
    }
}

fn send_pending_train_unit_actions(
    mut events: MessageReader<SendActionTrainUnit>,
    mut senders: Query<&mut MessageSender<ActionTrainUnitMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionTrainUnitMsg {
                unit_id: event.unit_id,
                chunk_id: event.chunk_id,
                cell: event.cell,
                target_profession: event.target_profession,
                manner: event.manner,
            });
            info!(
                "📤 Sent ActionTrainUnit via lightyear for unit {}",
                event.unit_id
            );
        }
    }
}

fn send_pending_explore_actions(
    mut events: MessageReader<SendActionExplore>,
    mut senders: Query<&mut MessageSender<ActionExploreMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(ActionExploreMsg {
                cell: event.cell,
                radius: event.radius,
            });
            info!("📤 Sent ActionExplore via lightyear");
        }
    }
}

// ─── Bulk data ──────────────────────────────────────────────────────

/// Max terrain chunks to decompress + insert per frame to avoid frame drops.
const MAX_TERRAIN_CHUNKS_PER_FRAME: usize = 4;

/// Pending terrain chunks waiting to be processed (buffered from HTTP receiver).
#[derive(Resource, Default)]
pub struct PendingTerrainChunks(pub Vec<TerrainChunkDataMsg>);

/// Process up to N pending terrain chunks per frame.
/// Drops stale chunks (camera moved away) BEFORE decompressing to save CPU/memory.
fn process_pending_terrain_chunks(
    mut pending: ResMut<PendingTerrainChunks>,
    mut cache: Option<ResMut<WorldCache>>,
    mut units_cache: Option<ResMut<UnitsCache>>,
    mut units_data_cache: Option<ResMut<UnitsDataCache>>,
    mut commands: Commands,
    terrain_query: Query<(Entity, &crate::rendering::terrain::components::Terrain)>,
    camera: Query<&Transform, With<crate::camera::MainCamera>>,
    streaming_config: Res<crate::state::resources::StreamingConfig>,
    mut contour_cache: ResMut<crate::rendering::territory::TerritoryContourCache>,
) {
    let Some(ref mut cache) = cache else { return };
    let Some(ref mut units_cache) = units_cache else {
        return;
    };
    let Some(ref mut units_data_cache) = units_data_cache else {
        return;
    };

    if pending.0.is_empty() {
        return;
    }

    // Compute current camera chunk to detect stale chunks
    let camera_chunk = camera.single().ok().map(|transform| {
        let pos = transform.translation.truncate();
        TerrainChunkId {
            x: pos.x.div_euclid(shared::constants::CHUNK_SIZE.x).ceil() as i32,
            y: pos.y.div_euclid(shared::constants::CHUNK_SIZE.y).ceil() as i32,
        }
    });

    let unload_dist = streaming_config.unload_distance;

    // First pass: drop stale chunks from the pending queue (cheap — no decompression)
    if let Some(ref cam) = camera_chunk {
        let before = pending.0.len();
        pending.0.retain(|msg| {
            let dx = (msg.chunk_id.x - cam.x).abs();
            let dy = (msg.chunk_id.y - cam.y).abs();
            dx <= unload_dist && dy <= unload_dist
        });
        let dropped = before - pending.0.len();
        if dropped > 0 {
            info!(
                "🗑️ Dropped {} stale pending chunks (camera moved away)",
                dropped
            );
        }
    }

    let to_process = pending.0.len().min(MAX_TERRAIN_CHUNKS_PER_FRAME);
    let batch: Vec<_> = pending.0.drain(..to_process).collect();

    for msg in batch {
        // Double-check staleness for this specific chunk (camera may have moved during processing)
        if let Some(ref cam) = camera_chunk {
            let dx = (msg.chunk_id.x - cam.x).abs();
            let dy = (msg.chunk_id.y - cam.y).abs();
            if dx > unload_dist || dy > unload_dist {
                continue;
            }
        }

        // Decompress + deserialize
        let decompressed = match shared::protocol::bulk_compress::decompress(&msg.compressed_data) {
            Ok(d) => d,
            Err(e) => {
                warn!(
                    "Failed to decompress terrain chunk ({},{}): {}",
                    msg.chunk_id.x, msg.chunk_id.y, e
                );
                continue;
            }
        };

        let (payload, _): (
            (
                shared::TerrainChunkData,
                Vec<shared::BiomeChunkData>,
                Vec<shared::grid::CellData>,
                Vec<shared::BuildingData>,
                Vec<shared::UnitData>,
                Option<shared::RoadChunkSdfData>,
                Vec<shared::protocol::TerritoryContourChunkData>,
                Vec<shared::StreetData>,
                shared::farming::Countryside,
            ),
            _,
        ) = match bincode::decode_from_slice(&decompressed, bincode::config::standard()) {
            Ok(v) => v,
            Err(e) => {
                warn!(
                    "Failed to decode terrain chunk ({},{}): {}",
                    msg.chunk_id.x, msg.chunk_id.y, e
                );
                continue;
            }
        };

        let (
            mut terrain_chunk_data,
            biome_chunk_data,
            cell_data,
            building_data,
            unit_data,
            road_sdf,
            contours,
            streets,
            country,
        ) = payload;

        let terrain_already_loaded =
            cache.is_terrain_loaded(&terrain_chunk_data.name, &terrain_chunk_data.id);

        if !terrain_already_loaded {
            // Apply road SDF to the terrain chunk before inserting into cache
            if let Some(road_sdf_data) = road_sdf {
                terrain_chunk_data.road_sdf_data = Some(road_sdf_data);
            }

            let is_update = cache.insert_terrain(&terrain_chunk_data);
            if is_update {
                let terrain_name = &terrain_chunk_data.name;
                let terrain_id = terrain_chunk_data.id;
                for (entity, terrain) in terrain_query.iter() {
                    if &terrain.name == terrain_name && terrain.id == terrain_id {
                        commands.entity(entity).despawn();
                        break;
                    }
                }
            }

            for chunk_data in &biome_chunk_data {
                cache.insert_biome(chunk_data);
            }
            cache.insert_cells(&cell_data);
        }

        // Always update buildings/units/contours — they can change after terrain is loaded
        // (e.g. new building constructed, unit moved in)
        cache.insert_buildings(&building_data);
        cache.insert_streets(msg.chunk_id, streets);
        cache.insert_country(msg.chunk_id, country);

        for unit in &unit_data {
            let cell = unit.current_cell;
            units_cache.add_unit(cell, unit.id);

            if let Some(slot_pos) = crate::networking::handlers::db_to_slot_position(
                unit.slot_type.clone(),
                unit.slot_index,
            ) {
                units_cache.set_unit_slot(cell, slot_pos, unit.id);
            }
            units_data_cache.insert_unit(unit.clone());
        }

        // Insert territory contours into cache
        for contour_data in &contours {
            contour_cache.add_contour(
                msg.chunk_id,
                contour_data.organization_id,
                contour_data
                    .segments
                    .iter()
                    .map(|s| s.to_contour_segment())
                    .collect(),
                Color::linear_rgba(
                    contour_data.border_color.r,
                    contour_data.border_color.g,
                    contour_data.border_color.b,
                    contour_data.border_color.a,
                ),
                Color::linear_rgba(
                    contour_data.fill_color.r,
                    contour_data.fill_color.g,
                    contour_data.fill_color.b,
                    contour_data.fill_color.a,
                ),
            );
        }
    }

    if !pending.0.is_empty() {
        info!(
            "🔄 {} terrain chunks still pending for next frame",
            pending.0.len()
        );
    }
}

fn receive_exploration_patch(
    mut receivers: Query<&mut MessageReceiver<ExplorationPatchMsg>>,
    mut cache: Option<ResMut<WorldCache>>,
) {
    let Some(ref mut cache) = cache else { return };
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            let data = match shared::protocol::bulk_compress::decompress(&msg.compressed_data) {
                Ok(d) => d,
                Err(e) => {
                    warn!("Failed to decompress exploration patch: {}", e);
                    continue;
                }
            };
            cache.apply_exploration_patch(
                msg.patch_x,
                msg.patch_y,
                msg.patch_width,
                msg.patch_height,
                &data,
            );
        }
    }
}

// ─── HTTP bulk poll systems ─────────────────────────────────────────

/// Poll terrain chunk results from HTTP async tasks and push into PendingTerrainChunks.
fn poll_http_terrain_results(
    http_receiver: Res<HttpTerrainReceiver>,
    mut pending: ResMut<PendingTerrainChunks>,
) {
    while let Some(chunks) = http_receiver.try_recv() {
        for (chunk_id, compressed_data) in chunks {
            pending.0.push(TerrainChunkDataMsg {
                chunk_id,
                compressed_data,
            });
        }
    }
}

/// Poll global data results from HTTP async tasks and insert into WorldCache.
fn poll_http_global_results(
    http_receiver: Res<HttpGlobalReceiver>,
    mut cache: Option<ResMut<WorldCache>>,
) {
    let Some(ref mut cache) = cache else { return };

    while let Some(result) = http_receiver.try_recv() {
        match result {
            HttpGlobalResult::Ocean(compressed_data) => {
                let decompressed =
                    match shared::protocol::bulk_compress::decompress(&compressed_data) {
                        Ok(d) => d,
                        Err(e) => {
                            warn!("Failed to decompress HTTP ocean data: {}", e);
                            continue;
                        }
                    };
                let (ocean_data, _): (shared::OceanData, _) =
                    match bincode::decode_from_slice(&decompressed, bincode::config::standard()) {
                        Ok(v) => v,
                        Err(e) => {
                            warn!("Failed to decode HTTP ocean data: {}", e);
                            continue;
                        }
                    };
                info!("✓ Received ocean data via HTTP: {}", ocean_data.name);
                cache.insert_ocean(ocean_data);
            }
            HttpGlobalResult::Lake(compressed_data) => {
                let decompressed =
                    match shared::protocol::bulk_compress::decompress(&compressed_data) {
                        Ok(d) => d,
                        Err(e) => {
                            warn!("Failed to decompress HTTP lake data: {}", e);
                            continue;
                        }
                    };
                let (lake_data, _): (shared::LakeData, _) =
                    match bincode::decode_from_slice(&decompressed, bincode::config::standard()) {
                        Ok(v) => v,
                        Err(e) => {
                            warn!("Failed to decode HTTP lake data: {}", e);
                            continue;
                        }
                    };
                info!("✓ Received lake data via HTTP: {}", lake_data.name);
                cache.insert_lake(lake_data);
            }
            HttpGlobalResult::TerrainGlobal(compressed_data) => {
                let decompressed =
                    match shared::protocol::bulk_compress::decompress(&compressed_data) {
                        Ok(d) => d,
                        Err(e) => {
                            warn!("Failed to decompress HTTP terrain global data: {}", e);
                            continue;
                        }
                    };
                let (data, _): (shared::TerrainGlobalData, _) =
                    match bincode::decode_from_slice(&decompressed, bincode::config::standard()) {
                        Ok(v) => v,
                        Err(e) => {
                            warn!("Failed to decode HTTP terrain global data: {}", e);
                            continue;
                        }
                    };
                info!(
                    "✓ Received terrain global data via HTTP: biome {}x{}, heightmap {}x{}",
                    data.biome_width,
                    data.biome_height,
                    data.heightmap_width,
                    data.heightmap_height
                );
                cache.insert_terrain_global(data);
            }
            HttpGlobalResult::Exploration(exploration) => {
                let data =
                    match shared::protocol::bulk_compress::decompress(&exploration.compressed_data)
                    {
                        Ok(d) => d,
                        Err(e) => {
                            warn!("Failed to decompress HTTP exploration map: {}", e);
                            continue;
                        }
                    };
                info!(
                    "✓ Received exploration map via HTTP: {}×{} ({} bytes)",
                    exploration.width,
                    exploration.height,
                    data.len()
                );
                cache.set_exploration_map(
                    exploration.width,
                    exploration.height,
                    data,
                    exploration.n_chunk_x,
                    exploration.n_chunk_y,
                );
            }
        }
    }
}

// ─── Step 2: Request send systems ────────────────────────────────────

fn send_inventory_requests(
    mut events: MessageReader<SendRequestInventory>,
    mut senders: Query<&mut MessageSender<RequestInventoryMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(RequestInventoryMsg {
                unit_id: event.unit_id,
            });
        }
    }
}

fn send_organization_at_cell_requests(
    mut events: MessageReader<SendRequestOrganizationAtCell>,
    mut senders: Query<&mut MessageSender<RequestOrganizationAtCellMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(RequestOrganizationAtCellMsg { cell: event.cell });
        }
    }
}

// ─── Remaining command senders (#138) ────────────────────────────────

fn send_create_lord(
    mut events: MessageReader<SendCreateLord>,
    mut senders: Query<&mut MessageSender<CreateLordMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(CreateLordMsg {
                first_name: event.first_name.clone(),
                gender: event.gender.clone(),
                portrait_layers: event.portrait_layers.clone(),
            });
        }
    }
}

fn send_found_hamlet(
    mut events: MessageReader<SendFoundHamlet>,
    mut senders: Query<&mut MessageSender<FoundHamletMsg>>,
) {
    for _event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(FoundHamletMsg);
        }
    }
}

fn send_move_unit_to_slot(
    mut events: MessageReader<SendMoveUnitToSlot>,
    mut senders: Query<&mut MessageSender<MoveUnitToSlotMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(MoveUnitToSlotMsg {
                unit_id: event.unit_id,
                cell: event.cell,
                from_slot: event.from_slot,
                to_slot: event.to_slot,
            });
        }
    }
}

fn send_assign_unit_to_slot(
    mut events: MessageReader<SendAssignUnitToSlot>,
    mut senders: Query<&mut MessageSender<AssignUnitToSlotMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(AssignUnitToSlotMsg {
                unit_id: event.unit_id,
                cell: event.cell,
                slot: event.slot,
            });
        }
    }
}

fn send_debug_create_organization(
    mut events: MessageReader<SendDebugCreateOrganization>,
    mut senders: Query<&mut MessageSender<DebugCreateOrganizationMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(DebugCreateOrganizationMsg {
                name: event.name.clone(),
                organization_type: event.organization_type,
                cell: event.cell,
                parent_organization_id: event.parent_organization_id,
            });
        }
    }
}

fn send_debug_delete_organization(
    mut events: MessageReader<SendDebugDeleteOrganization>,
    mut senders: Query<&mut MessageSender<DebugDeleteOrganizationMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(DebugDeleteOrganizationMsg {
                organization_id: event.organization_id,
            });
        }
    }
}

fn send_debug_spawn_unit(
    mut events: MessageReader<SendDebugSpawnUnit>,
    mut senders: Query<&mut MessageSender<DebugSpawnUnitMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(DebugSpawnUnitMsg { cell: event.cell });
        }
    }
}

// ─── Lord lifecycle receivers (#138) ─────────────────────────────────

fn receive_lord_created(
    mut receivers: Query<&mut MessageReceiver<LordCreatedMsg>>,
    mut player_info: ResMut<PlayerInfo>,
    mut next_app_state: ResMut<NextState<AppState>>,
    mut inventory_events: MessageWriter<SendRequestInventory>,
    http_client: Res<HttpBulkClient>,
    global_sender: Res<HttpGlobalSender>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Lord created via lightyear: {} (ID: {})",
                msg.unit_data.full_name(),
                msg.unit_data.id
            );
            let unit_id = msg.unit_data.id;
            player_info.set_lord(msg.unit_data);
            inventory_events.write(SendRequestInventory { unit_id });
            next_app_state.set(AppState::InGame);

            // Spawn HTTP fetches for global bulk data
            let client = http_client.clone();
            let sender = global_sender.clone();
            let world = world_name();
            IoTaskPool::get()
                .spawn(async_compat::Compat::new(async move {
                    let (ocean, lake, terrain_global, exploration) = futures::future::join4(
                        client.fetch_ocean(&world),
                        client.fetch_lake(&world),
                        client.fetch_terrain_global(&world),
                        client.fetch_exploration(&world),
                    )
                    .await;
                    if let Ok(data) = ocean {
                        let _ = sender.tx.send(HttpGlobalResult::Ocean(data));
                    }
                    if let Ok(data) = lake {
                        let _ = sender.tx.send(HttpGlobalResult::Lake(data));
                    }
                    if let Ok(data) = terrain_global {
                        let _ = sender.tx.send(HttpGlobalResult::TerrainGlobal(data));
                    }
                    if let Ok(data) = exploration {
                        let _ = sender.tx.send(HttpGlobalResult::Exploration(data));
                    }
                }))
                .detach();
        }
    }
}

fn receive_lord_create_error(mut receivers: Query<&mut MessageReceiver<LordCreateErrorMsg>>) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            warn!("Failed to create lord: {}", msg.reason);
        }
    }
}

// ─── Step 2: Event receiver systems ──────────────────────────────────

fn receive_inventory_data(
    mut receivers: Query<&mut MessageReceiver<InventoryDataMsg>>,
    mut cache: ResMut<InventoryCache>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            cache.set_inventory(msg.unit_id, msg.items);
            info!(
                "✓ Received inventory for unit {} via lightyear",
                msg.unit_id
            );
        }
    }
}

fn receive_worn_buildings(
    mut receivers: Query<&mut MessageReceiver<WornBuildingsMsg>>,
    mut cache: ResMut<InventoryCache>,
) {
    for mut receiver in &mut receivers {
        for WornBuildingsMsg(buildings) in receiver.receive() {
            cache.worn_buildings = Some(buildings);
        }
    }
}

/// Whatever the screen: the first one may come before the map.
fn receive_wildlife(
    mut receivers: Query<&mut MessageReceiver<WildlifeMsg>>,
    mut of_flocks: Query<&mut MessageReceiver<FlocksMsg>>,
    mut wildlife: ResMut<Wildlife>,
    mut flocks: ResMut<Flocks>,
) {
    for mut receiver in &mut of_flocks {
        if let Some(FlocksMsg(all)) = receiver.receive().last() {
            flocks.0 = all;
        }
    }
    for mut receiver in &mut receivers {
        if let Some(seen) = receiver.receive().last() {
            wildlife.0 = seen;
        }
    }
}

fn receive_unit_profession_changed(
    mut receivers: Query<&mut MessageReceiver<UnitProfessionChangedMsg>>,
    mut units_data_cache: Option<ResMut<UnitsDataCache>>,
    mut commands: Commands,
    unit_query: Query<(Entity, &crate::ui::components::SlotUnitSprite)>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Unit {} profession changed to {:?} via lightyear",
                msg.unit_id, msg.new_profession
            );
            if let Some(ref mut data_cache) = units_data_cache {
                if let Some(unit) = data_cache.get_unit_mut(msg.unit_id) {
                    unit.profession = msg.new_profession;
                    if let Some(url) = &msg.new_avatar_url {
                        unit.avatar_url = Some(url.clone());
                    }
                }
            }
            // Despawn unit sprite to trigger re-render with new portrait
            for (entity, sprite) in unit_query.iter() {
                if sprite.unit_id == msg.unit_id {
                    commands.entity(entity).despawn();
                    break;
                }
            }
        }
    }
}

fn receive_unit_work_status_update(
    mut receivers: Query<&mut MessageReceiver<UnitWorkStatusUpdateMsg>>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "Unit {} work status: {:?} via lightyear",
                msg.unit_id, msg.working_on_action_id
            );
        }
    }
}

fn receive_road_chunk_sdf_update(
    mut receivers: Query<&mut MessageReceiver<RoadChunkSdfUpdateMsg>>,
    mut cache: Option<ResMut<WorldCache>>,
    mut commands: Commands,
    terrain_query: Query<(Entity, &crate::rendering::terrain::components::Terrain)>,
) {
    let Some(ref mut cache) = cache else { return };
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Road SDF update for chunk ({},{}) via lightyear",
                msg.chunk_id.x, msg.chunk_id.y
            );
            let storage_key = format!("{}_{}_{}", msg.terrain_name, msg.chunk_id.x, msg.chunk_id.y);
            let terrain_chunk_opt = cache
                .loaded_terrains()
                .find(|t| t.get_storage_key() == storage_key)
                .cloned();
            if let Some(mut updated_terrain) = terrain_chunk_opt {
                updated_terrain.road_sdf_data = Some(msg.road_sdf_data);
                cache.insert_terrain(&updated_terrain);
                let terrain_id = updated_terrain.id;
                for (entity, terrain) in terrain_query.iter() {
                    if terrain.name == msg.terrain_name && terrain.id == terrain_id {
                        commands.entity(entity).despawn();
                        break;
                    }
                }
            }
        }
    }
}

fn receive_streets_update(
    mut receivers: Query<&mut MessageReceiver<StreetsUpdateMsg>>,
    mut cache: Option<ResMut<WorldCache>>,
) {
    let Some(cache) = &mut cache else { return };
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            cache.insert_streets(msg.chunk_id, msg.streets);
        }
    }
}

fn receive_fields_update(
    mut receivers: Query<&mut MessageReceiver<FieldsUpdateMsg>>,
    mut cache: Option<ResMut<WorldCache>>,
) {
    let Some(cache) = &mut cache else { return };
    for mut receiver in receivers.iter_mut() {
        for FieldsUpdateMsg(fields) in receiver.receive() {
            cache.update_fields(fields);
        }
    }
}

fn receive_domain(mut receivers: Query<&mut MessageReceiver<DomainMsg>>, mut domain: ResMut<Domain>) {
    for mut receiver in receivers.iter_mut() {
        if let Some(said) = receiver.receive().last() {
            *domain = said.into();
        }
    }
}

/// Something was built, grows or was removed, by anyone.
fn receive_building_update(
    mut receivers: Query<&mut MessageReceiver<BuildingUpdateMsg>>,
    mut cache: Option<ResMut<WorldCache>>,
) {
    let Some(cache) = &mut cache else { return };
    for mut receiver in receivers.iter_mut() {
        for BuildingUpdateMsg { cell, building } in receiver.receive() {
            let Some(building) = building else {
                cache.remove_building(&cell);
                continue;
            };
            // The houses of the chunk beside may have to make way.
            let TerrainChunkId { x, y } = building.base_data.chunk;
            let mut around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| TerrainChunkId { x: x + dx, y: y + dy }));
            if around.any(|chunk| cache.get_terrain(&world_name(), &chunk).is_some()) {
                cache.insert_buildings(&[building]);
            }
        }
    }
}

fn receive_territory_contour_update(
    mut receivers: Query<&mut MessageReceiver<TerritoryContourUpdateMsg>>,
    mut contour_cache: ResMut<crate::rendering::territory::TerritoryContourCache>,
    mut commands: Commands,
    drawn: Query<(Entity, &crate::rendering::territory::TerritoryContourEntity)>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Territory contour update for chunk ({},{}) via lightyear",
                msg.chunk_id.x, msg.chunk_id.y
            );
            for contour_data in &msg.contours {
                // The border has moved: it will be drawn again.
                let same = |one: &crate::rendering::territory::TerritoryContourEntity| {
                    (one.chunk_id, one.organization_id) == (msg.chunk_id, contour_data.organization_id)
                };
                drawn.iter().filter(|(_, one)| same(one)).for_each(|(entity, _)| commands.entity(entity).despawn());
                contour_cache.add_contour(
                    msg.chunk_id,
                    contour_data.organization_id,
                    contour_data
                        .segments
                        .iter()
                        .map(|s| s.to_contour_segment())
                        .collect(),
                    Color::linear_rgba(
                        contour_data.border_color.r,
                        contour_data.border_color.g,
                        contour_data.border_color.b,
                        contour_data.border_color.a,
                    ),
                    Color::linear_rgba(
                        contour_data.fill_color.r,
                        contour_data.fill_color.g,
                        contour_data.fill_color.b,
                        contour_data.fill_color.a,
                    ),
                );
            }
        }
    }
}

fn receive_territory_border_sdf_update(
    mut receivers: Query<&mut MessageReceiver<TerritoryBorderSdfUpdateMsg>>,
    mut border_cache: ResMut<crate::rendering::territory::TerritoryBorderSdfCache>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "[DEPRECATED] Territory border SDF update for chunk ({},{}) via lightyear",
                msg.chunk_id.x, msg.chunk_id.y
            );
            border_cache
                .chunks
                .insert((msg.chunk_id.x, msg.chunk_id.y), msg.border_sdf_data_list);
        }
    }
}

fn receive_hamlet_founded(
    mut receivers: Query<&mut MessageReceiver<HamletFoundedMsg>>,
    mut player_info: ResMut<PlayerInfo>,
    mut debug_cells: ResMut<TerritoryDebugCells>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Hamlet '{}' founded (org ID: {}) via lightyear",
                msg.name, msg.organization_id
            );
            let lord_unit_id = player_info.lord.as_ref().map(|l| l.id);
            let camp_cap = shared::BuildingTypeEnum::Campement.housing_capacity() as i32;
            player_info.organization = Some(shared::OrganizationSummary {
                id: msg.organization_id,
                name: msg.name.clone(),
                organization_type: shared::OrganizationType::Hamlet,
                leader_unit_id: lord_unit_id,
                population: camp_cap,
                named_unit_count: 0,
                population_capacity: camp_cap,
                emblem_url: None,
                upkeep: Default::default(),
            });
            debug_cells.0 = msg.territory_cells.clone();
        }
    }
}

fn receive_population_changed(
    mut receivers: Query<&mut MessageReceiver<PopulationChangedMsg>>,
    mut player_info: ResMut<PlayerInfo>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "Population changed: org {} pop {} / {} ({} named) via lightyear",
                msg.organization_id,
                msg.new_population,
                msg.population_capacity,
                msg.named_unit_count
            );
            if let Some(ref mut org) = player_info.organization {
                if org.id == msg.organization_id {
                    org.population = msg.new_population;
                    org.named_unit_count = msg.named_unit_count;
                    org.population_capacity = msg.population_capacity;
                }
            }
        }
    }
}

fn receive_organization_at_cell(
    mut receivers: Query<&mut MessageReceiver<OrganizationAtCellMsg>>,
    mut current_organization: Option<ResMut<CurrentOrganization>>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            if let Some(ref mut current) = current_organization {
                current.update(msg.cell, msg.organization.clone());
            }
        }
    }
}

fn receive_unit_slot_updated(
    mut receivers: Query<&mut MessageReceiver<UnitSlotUpdatedMsg>>,
    mut units_cache: Option<ResMut<UnitsCache>>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Unit {} slot updated at ({},{}) via lightyear",
                msg.unit_id, msg.cell.q, msg.cell.r
            );
            if let Some(ref mut cache) = units_cache {
                // Remove unit from its old slot first
                if let Some(old_slot) = cache.get_unit_slot(&msg.cell, msg.unit_id) {
                    cache.remove_unit_from_slot(msg.cell, old_slot);
                }
                // Then set the new slot
                if let Some(slot_pos) = msg.slot_position {
                    cache.set_unit_slot(msg.cell, slot_pos, msg.unit_id);
                }
            }
        }
    }
}

fn receive_hamlet_found_error(
    mut receivers: Query<&mut MessageReceiver<HamletFoundErrorMsg>>,
    mut notifications: ResMut<NotificationState>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            warn!("❌ Hamlet founding failed: {}", msg.reason);
            notifications.push_error(msg.reason);
        }
    }
}

fn receive_debug_messages(
    mut debug_created: Query<&mut MessageReceiver<DebugOrganizationCreatedMsg>>,
    mut debug_deleted: Query<&mut MessageReceiver<DebugOrganizationDeletedMsg>>,
    mut debug_error: Query<&mut MessageReceiver<DebugErrorMsg>>,
    mut debug_spawned: Query<&mut MessageReceiver<DebugUnitSpawnedMsg>>,
) {
    for mut receiver in debug_created.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Debug: Organization '{}' created (ID: {}) via lightyear",
                msg.name, msg.organization_id
            );
        }
    }
    for mut receiver in debug_deleted.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Debug: Organization {} deleted via lightyear",
                msg.organization_id
            );
        }
    }
    for mut receiver in debug_error.iter_mut() {
        for msg in receiver.receive() {
            warn!("Debug error via lightyear: {}", msg.reason);
        }
    }
    for mut receiver in debug_spawned.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "✓ Debug: Unit spawned: {} via lightyear",
                msg.unit_data.full_name()
            );
        }
    }
}

// ─── Destroy building ──────────────────────────────────────────────

fn send_destroy_building(
    mut events: MessageReader<SendDestroyBuilding>,
    mut senders: Query<&mut MessageSender<DestroyBuildingMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(DestroyBuildingMsg { cell: event.cell });
        }
    }
}

fn receive_building_destroyed(
    mut receivers: Query<&mut MessageReceiver<BuildingDestroyedMsg>>,
    mut world_cache: Option<ResMut<WorldCache>>,
    mut player_info: ResMut<PlayerInfo>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "Building {} destroyed at ({},{}) via lightyear",
                msg.building_id, msg.cell.q, msg.cell.r
            );
            if let Some(ref mut cache) = world_cache {
                cache.remove_building(&msg.cell);
            }
            if let Some(ref mut org) = player_info.organization {
                org.population = msg.new_population;
                org.population_capacity = msg.population_capacity;
            }
        }
    }
}

// ─── Liquidate organization ────────────────────────────────────────

fn send_liquidate_organization(
    mut events: MessageReader<SendLiquidateOrganization>,
    mut senders: Query<&mut MessageSender<LiquidateOrganizationMsg>>,
) {
    for _event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(LiquidateOrganizationMsg);
        }
    }
}

fn send_stop_work(
    mut events: MessageReader<SendStopWork>,
    mut senders: Query<&mut MessageSender<StopWorkMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(StopWorkMsg { action_id: event.0 });
        }
    }
}

fn send_equip_item(
    mut events: MessageReader<SendEquipItem>,
    mut senders: Query<&mut MessageSender<EquipItemMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(event.0);
        }
    }
}

fn send_land_orders(
    mut guards: MessageReader<SendGuardLand>,
    mut looks: MessageReader<SendLookAtStanding>,
    mut guard: Query<&mut MessageSender<shared::protocol::standing::GuardLandMsg>>,
    mut look: Query<&mut MessageSender<shared::protocol::standing::LookAtStandingMsg>>,
) {
    if let Some(mut sender) = guard.iter_mut().next() {
        guards.read().for_each(|event| sender.send::<ReliableGameChannel>(event.0.clone()));
    }
    if let Some(mut sender) = look.iter_mut().next() {
        looks.read().for_each(|_| sender.send::<ReliableGameChannel>(shared::protocol::standing::LookAtStandingMsg));
    }
}

fn send_farm_orders(
    mut tending: MessageReader<SendTendFields>,
    mut rotations: MessageReader<SendSetRotation>,
    mut tend: Query<&mut MessageSender<TendFieldsMsg>>,
    mut rotate: Query<&mut MessageSender<SetRotationMsg>>,
) {
    for event in tending.read() {
        if let Some(mut sender) = tend.iter_mut().next() {
            sender.send::<ReliableGameChannel>(event.0.clone());
        }
    }
    for event in rotations.read() {
        if let Some(mut sender) = rotate.iter_mut().next() {
            sender.send::<ReliableGameChannel>(event.0.clone());
        }
    }
}

fn send_paint_fields(
    mut events: MessageReader<SendPaintFields>,
    mut senders: Query<&mut MessageSender<PaintFieldsMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(event.0.clone());
        }
    }
}

fn send_erase_street(
    mut events: MessageReader<SendEraseStreet>,
    mut senders: Query<&mut MessageSender<EraseStreetMsg>>,
) {
    for SendEraseStreet(asked) in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(*asked);
        }
    }
}

fn send_fight(
    mut choices: MessageReader<SendFightChoice>,
    mut stances: MessageReader<SendStance>,
    mut challenges: MessageReader<SendChallenge>,
    mut troops: MessageReader<SendTroop>,
    mut surveys: MessageReader<SendSurvey>,
    mut fights: Query<&mut MessageSender<shared::protocol::combat::FightChoiceMsg>>,
    mut people: Query<&mut MessageSender<shared::protocol::combat::SetStanceMsg>>,
    mut rivals: Query<&mut MessageSender<shared::protocol::combat::ChallengeMsg>>,
    mut groups: Query<&mut MessageSender<shared::protocol::combat::SetTroopMsg>>,
    mut teams: Query<&mut MessageSender<shared::protocol::survey::SurveyMsg>>,
) {
    if let Some(mut sender) = teams.iter_mut().next() {
        surveys.read().for_each(|event| sender.send::<ReliableGameChannel>(event.0.clone()));
    }
    if let Some(mut sender) = groups.iter_mut().next() {
        troops.read().for_each(|event| sender.send::<ReliableGameChannel>(event.0.clone()));
    }
    if let Some(mut sender) = rivals.iter_mut().next() {
        challenges.read().for_each(|event| sender.send::<ReliableGameChannel>(event.0));
    }
    if let Some(mut sender) = fights.iter_mut().next() {
        choices.read().for_each(|event| sender.send::<ReliableGameChannel>(event.0));
    }
    if let Some(mut sender) = people.iter_mut().next() {
        stances.read().for_each(|event| sender.send::<ReliableGameChannel>(event.0));
    }
}

fn send_protect(mut events: MessageReader<SendProtect>, mut senders: Query<&mut MessageSender<ProtectMsg>>) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(event.0);
        }
    }
}

fn send_set_upkeep(
    mut events: MessageReader<SendSetUpkeep>,
    mut senders: Query<&mut MessageSender<SetUpkeepMsg>>,
    mut player: ResMut<PlayerInfo>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(SetUpkeepMsg(event.0));
            if let Some(domain) = &mut player.organization {
                domain.upkeep = event.0;
            }
        }
    }
}

fn send_debug_time(
    mut events: MessageReader<SendDebugTime>,
    mut senders: Query<&mut MessageSender<DebugTimeMsg>>,
) {
    for event in events.read() {
        if let Some(mut sender) = senders.iter_mut().next() {
            sender.send::<ReliableGameChannel>(event.0.clone());
        }
    }
}

fn receive_organization_liquidated(
    mut receivers: Query<&mut MessageReceiver<OrganizationLiquidatedMsg>>,
    mut player_info: ResMut<PlayerInfo>,
    mut commands: Commands,
    contour_entities: Query<(Entity, &crate::rendering::territory::TerritoryContourEntity)>,
    mut contour_cache: ResMut<crate::rendering::territory::TerritoryContourCache>,
    mut world_cache: Option<ResMut<crate::state::resources::WorldCache>>,
    http_client: Res<HttpBulkClient>,
    http_sender: Res<HttpTerrainSender>,
    mut next_game_view: ResMut<NextState<crate::states::GameView>>,
) {
    for mut receiver in receivers.iter_mut() {
        for msg in receiver.receive() {
            info!(
                "Organization {} liquidated via lightyear ({} chunks affected)",
                msg.organization_id, msg.affected_chunks.len()
            );

            player_info.organization = None;

            // Despawn all territory contour entities for this org
            for (entity, contour) in contour_entities.iter() {
                if contour.organization_id == msg.organization_id {
                    commands.entity(entity).despawn();
                }
            }

            // Clear contour cache for this org
            contour_cache.remove_organization(msg.organization_id);

            // Clear buildings from WorldCache for affected chunks
            if let Some(ref mut cache) = world_cache {
                let cells_to_remove: Vec<_> = cache
                    .loaded_buildings()
                    .map(|b| b.base_data.cell)
                    .collect();
                for cell in &cells_to_remove {
                    cache.remove_building(cell);
                }
            }

            // Re-fetch affected chunks to get clean state (buildings gone)
            for chunk_id in &msg.affected_chunks {
                let sender = http_sender.clone();
                let client = http_client.client.clone();
                let base_url = http_client.base_url.clone();
                let cid = *chunk_id;
                let world = world_name();

                IoTaskPool::get()
                    .spawn(async_compat::Compat::new(async move {
                        let body = serde_json::json!({
                            "terrain_name": world,
                            "chunk_ids": [[cid.x, cid.y]],
                        });
                        match client
                            .post(format!("{}/api/terrain/chunks", base_url))
                            .json(&body)
                            .send()
                            .await
                        {
                            Ok(response) => match response.bytes().await {
                                Ok(bytes) => {
                                    match crate::networking::client::http_client::parse_terrain_response_pub(&bytes) {
                                        Ok(parsed) => { let _ = sender.tx.send(parsed); }
                                        Err(e) => bevy::log::error!("HTTP terrain parse error: {}", e),
                                    }
                                }
                                Err(e) => bevy::log::error!("HTTP terrain response error: {}", e),
                            },
                            Err(e) => bevy::log::error!("HTTP terrain request error: {}", e),
                        }
                    }))
                    .detach();
            }

            // Switch back to map view (closes management panel)
            next_game_view.set(crate::states::GameView::Map);
        }
    }
}
