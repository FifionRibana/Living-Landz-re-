use bevy::prelude::*;
use lightyear::prelude::*;

use crate::protocol::{
    channels::{
        ExplorationChannel, ReliableGameChannel,
    },
    components::{LordLook, LordPosition, OwnedByPlayer},
    combat::{BattleMsg, ChallengeMsg, FightChoiceMsg, FightMsg, SetStanceMsg, SetTroopMsg, TroopsMsg},
    standing::{GuardLandMsg, LookAtStandingMsg, StandingMsg},
    survey::{ExpansionMsg, SurveyMsg},
    people::{ForecastMsg, PeopleMsg, RequestForecastMsg, RequestPeopleMsg},
    messages::{
        ActionBuildBuildingMsg, ActionBuildRoadMsg, ActionCompletedMsg, ActionCraftResourceMsg,
        ActionErrorMsg, OrderQuestionMsg, UnitsGoneMsg, ActionExploreMsg, ActionHarvestResourceMsg, ActionMoveUnitMsg,
        ActionStatusMsg, ActionTrainUnitMsg, DebugErrorMsg, DebugOrganizationCreatedMsg,
        DebugOrganizationDeletedMsg, DebugUnitSpawnedMsg, ExplorationPatchMsg,
        GameDataMsg, HamletFoundErrorMsg, HamletFoundedMsg, InventoryDataMsg,
        LoginSuccessMsg, LordDataMsg,
        OrganizationAtCellMsg, PlayerOrganizationDataMsg, PopulationChangedMsg,
        RequestInventoryMsg,
        RequestOrganizationAtCellMsg,
        RoadChunkSdfUpdateMsg, BuildingUpdateMsg, StreetsUpdateMsg, FieldsUpdateMsg, DomainMsg, EraseStreetMsg, PaintFieldsMsg, SetRotationMsg, TendFieldsMsg,
        TerritoryBorderCellsMsg, TerritoryBorderSdfUpdateMsg, TerritoryContourUpdateMsg,
        UnitPositionUpdatedMsg, UnitProfessionChangedMsg, UnitSlotUpdatedMsg,
        UnitWorkStatusUpdateMsg,
        CreateLordMsg, FoundHamletMsg, MoveUnitToSlotMsg, AssignUnitToSlotMsg,
        SendMessageMsg, DebugCreateOrganizationMsg, DebugDeleteOrganizationMsg,
        DebugSpawnUnitMsg, LordCreatedMsg, LordCreateErrorMsg,
        DestroyBuildingMsg, BuildingDestroyedMsg,
        DebugTimeMsg, StopWorkMsg, EquipItemMsg, SetUpkeepMsg, WornBuildingsMsg, WildlifeMsg, FlocksMsg, ProtectMsg, LiquidateOrganizationMsg, OrganizationLiquidatedMsg,
    },
};

// === Protocol Plugin ===
pub struct ProtocolPlugin;

impl Plugin for ProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.register_component::<LordPosition>()
            .add_prediction();
        // PAS d'add_interpolation_with pour l'instant

        app.register_component::<OwnedByPlayer>().add_prediction();
        app.register_component::<LordLook>();

        app.add_channel::<ReliableGameChannel>(ChannelSettings {
            mode: ChannelMode::OrderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::Bidirectional);

        // Exploration patches remain on lightyear (incremental updates)
        app.add_channel::<ExplorationChannel>(ChannelSettings {
            mode: ChannelMode::UnorderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::ServerToClient);

    // Messages: client → server
        app.register_message::<ActionMoveUnitMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ActionBuildBuildingMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ActionBuildRoadMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ActionHarvestResourceMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ActionCraftResourceMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ActionTrainUnitMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ActionExploreMsg>()
            .add_direction(NetworkDirection::ClientToServer);

        // Messages: server → client
        app.register_message::<ActionStatusMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<UnitsGoneMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<OrderQuestionMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<ActionErrorMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<UnitPositionUpdatedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<ActionCompletedMsg>()
            .add_direction(NetworkDirection::ServerToClient);

        // Post-login data messages: server → client
        app.register_message::<LoginSuccessMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<LordDataMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<PlayerOrganizationDataMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<GameDataMsg>()
            .add_direction(NetworkDirection::ServerToClient);

        // Exploration patches remain on lightyear (incremental updates)
        app.register_message::<ExplorationPatchMsg>()
            .add_direction(NetworkDirection::ServerToClient);

        // Client → Server requests (#137 Step 2)
        app.register_message::<RequestPeopleMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<RequestForecastMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<RequestInventoryMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<RequestOrganizationAtCellMsg>()
            .add_direction(NetworkDirection::ClientToServer);

        // Server → Client events (#137 Step 2)
        app.register_message::<PeopleMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<ForecastMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<WornBuildingsMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<WildlifeMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<FlocksMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<BattleMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<TroopsMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<ExpansionMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<StandingMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<GuardLandMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<LookAtStandingMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<SurveyMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<SetTroopMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<FightMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<FightChoiceMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ChallengeMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<SetStanceMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ProtectMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<InventoryDataMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<UnitProfessionChangedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<UnitWorkStatusUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<RoadChunkSdfUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<BuildingUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<StreetsUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<DomainMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<FieldsUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<TerritoryContourUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<TerritoryBorderSdfUpdateMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<TerritoryBorderCellsMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<PopulationChangedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<HamletFoundedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<HamletFoundErrorMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<OrganizationAtCellMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<UnitSlotUpdatedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<DebugOrganizationCreatedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<DebugOrganizationDeletedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<DebugUnitSpawnedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<DebugErrorMsg>()
            .add_direction(NetworkDirection::ServerToClient);

        // Remaining client → server commands (migrated from tungstenite #138)
        app.register_message::<CreateLordMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<FoundHamletMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<MoveUnitToSlotMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<AssignUnitToSlotMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<SendMessageMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<DebugCreateOrganizationMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<DebugDeleteOrganizationMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<DebugSpawnUnitMsg>()
            .add_direction(NetworkDirection::ClientToServer);

        // Lord lifecycle responses: server → client
        app.register_message::<LordCreatedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<LordCreateErrorMsg>()
            .add_direction(NetworkDirection::ServerToClient);

        // Destroy / Liquidate (#216)
        app.register_message::<DestroyBuildingMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<BuildingDestroyedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<StopWorkMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<EquipItemMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<EraseStreetMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<PaintFieldsMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<TendFieldsMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<SetRotationMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<SetUpkeepMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<DebugTimeMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<LiquidateOrganizationMsg>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<OrganizationLiquidatedMsg>()
            .add_direction(NetworkDirection::ServerToClient);
    }
}
