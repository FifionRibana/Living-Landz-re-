//! What a click asks of the server.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use shared::constants::CHUNK_SIZE;
use shared::grid::{GridCell, GridConfig};
use shared::protocol::combat::{ChallengeMsg, FightChoiceMsg, SetStanceMsg};
use shared::protocol::standing::GuardLandMsg;
use shared::protocol::messages::{DebugTimeMsg, EquipItemMsg, EraseStreetMsg, PaintFieldsMsg, ProtectMsg, Protection, SetRotationMsg, TendFieldsMsg};
use shared::{BuildingTypeEnum, Manner, ProfessionEnum, ResourceSpecificTypeEnum, TerrainChunkId, UpkeepRule};

use super::question::{Question, Work};
use super::sheet::Page;
use super::troops::{self, Change};
use super::{Group, Nav, facts::Facts};
use crate::grid::resources::{FieldBrush, SelectedHexes, Tool, Verdicts};
use crate::networking::client::game_client::*;
use crate::states::{GameView, Overlay};
use crate::ui::resources::{CellState, UnitSelectionState};

/// Cells seen by someone exploring around them.
const EXPLORED_RADIUS: i32 = 3;

/// Asked of the chosen people, on the cell of the sheet.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Order {
    Come,
    Found,
    Build(BuildingTypeEnum),
    Demolish,
    Craft(i32),
    Gather(ResourceSpecificTypeEnum),
    Explore,
    /// Along the preview, from the first cell chosen to the last.
    Street,
    /// The street that already joins the first cell chosen to the last.
    EraseStreet,
    /// The cells painted, with the plant chosen or back to the grass.
    Fields,
    /// The chosen person learns a trade, where they are.
    Train(ProfessionEnum),
    Dissolve,
    /// Debug: how many times faster the actions to come run.
    Speed(u64),
    /// Stop a work, which would repeat, or the site of a building.
    Stop(u64),
    /// Debug: end an action now.
    Finish(u64),
    /// The answer about the last work ordered, which its people were too tired for.
    Answer(Manner),
    GiveUp,
    /// The fields of the farm.
    Tend,
    /// Someone goes round the parcels of the domain.
    Guard(u64),
    /// Add a crop to the rotation of the field, 0 for a rest, or take one away.
    Rotate(i16),
    Unrotate(usize),
    /// Give an object to someone, or take it back.
    Equip(EquipItemMsg),
    /// When the craftsmen of the domain repair by themselves.
    Upkeep(UpkeepRule),
    /// Keep the wild animals away from the flock or the field.
    Protect(Protection),
    /// An answer in a fight.
    Fight(FightChoiceMsg),
    CloseFight(u64),
    /// Our lord defies the one of another player.
    Challenge(ChallengeMsg),
    /// What someone does in a fight when nobody chooses for them.
    Stance(SetStanceMsg),
    /// The people of a group, or of a new one.
    Troop(Option<u64>, Change),
}

#[derive(SystemParam)]
pub(super) struct Orders<'w> {
    moves: MessageWriter<'w, SendActionMoveUnit>,
    founds: MessageWriter<'w, SendFoundHamlet>,
    builds: MessageWriter<'w, SendActionBuildBuilding>,
    demolishes: MessageWriter<'w, SendDestroyBuilding>,
    crafts: MessageWriter<'w, SendActionCraftResource>,
    gathers: MessageWriter<'w, SendActionHarvestResource>,
    explores: MessageWriter<'w, SendActionExplore>,
    streets: MessageWriter<'w, SendActionBuildRoad>,
    erasures: MessageWriter<'w, SendEraseStreet>,
    fields: MessageWriter<'w, SendPaintFields>,
    farms: MessageWriter<'w, SendTendFields>,
    rounds: MessageWriter<'w, SendGuardLand>,
    rotations: MessageWriter<'w, SendSetRotation>,
    trainings: MessageWriter<'w, SendActionTrainUnit>,
    ends: MessageWriter<'w, SendLiquidateOrganization>,
    debug: MessageWriter<'w, SendDebugTime>,
    stops: MessageWriter<'w, SendStopWork>,
    equips: MessageWriter<'w, SendEquipItem>,
    upkeeps: MessageWriter<'w, SendSetUpkeep>,
    guards: MessageWriter<'w, SendProtect>,
    fights: MessageWriter<'w, SendFightChoice>,
    stances: MessageWriter<'w, SendStance>,
    challenges: MessageWriter<'w, SendChallenge>,
    musters: MessageWriter<'w, SendTroop>,
    troops: Res<'w, super::battle::Troops>,
    under_way: ResMut<'w, super::fight::Fights>,
    battles: ResMut<'w, super::battle::Battles>,
    question: ResMut<'w, Question>,
}

pub(super) fn send(
    clicked: Query<(&Interaction, &Order), Changed<Interaction>>,
    facts: Facts,
    grid: Res<GridConfig>,
    mut selected: ResMut<SelectedHexes>,
    inside: Res<CellState>,
    chosen: Res<UnitSelectionState>,
    mut nav: ResMut<Nav>,
    mut orders: Orders,
    mut brush: ResMut<FieldBrush>,
    verdicts: Res<Verdicts>,
) {
    for (interaction, order) in &clicked {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *order {
            Order::Street => {
                if let (Some(first), Some(last)) = (selected.ids.first(), selected.ids.last()) {
                    orders.streets.write(SendActionBuildRoad {
                        start_cell: GridCell::from_hex(first),
                        end_cell: GridCell::from_hex(last),
                    });
                    selected.clear();
                }
                continue;
            }
            Order::EraseStreet => {
                if let (Some(first), Some(last)) = (selected.ids.first(), selected.ids.last()) {
                    let (from, to) = (GridCell::from_hex(first), GridCell::from_hex(last));
                    orders.erasures.write(SendEraseStreet(EraseStreetMsg { from, to }));
                    selected.clear();
                }
                continue;
            }
            Order::Fields => {
                let plant = match brush.tool {
                    Some(Tool::Plant(id)) => Some(id),
                    Some(Tool::Grass) => None,
                    None => continue,
                };
                orders.fields.write(SendPaintFields(PaintFieldsMsg { plant, cells: verdicts.accepted() }));
                brush.cells.clear();
                continue;
            }
            Order::Guard(id) => {
                if let Some(person) = facts.person(id) {
                    orders.work(Work::Guard(SendGuardLand(GuardLandMsg {
                        chunk_id: chunk_of(&grid, &person.cell),
                        cell: person.cell,
                        unit_ids: vec![id],
                        manner: Manner::Ask,
                    })));
                }
                continue;
            }
            Order::Train(target_profession) => {
                if let Some(person) = chosen.primary().and_then(|id| facts.person(id)) {
                    orders.work(Work::Train(SendActionTrainUnit {
                        unit_id: person.id,
                        chunk_id: chunk_of(&grid, &person.cell),
                        cell: person.cell,
                        target_profession,
                        manner: Manner::Ask,
                    }));
                }
                continue;
            }
            Order::Dissolve => {
                orders.ends.write(SendLiquidateOrganization);
                nav.tabs.remove(&Group::Dissolve);
                continue;
            }
            Order::Speed(factor) => {
                orders
                    .debug
                    .write(SendDebugTime(DebugTimeMsg::Speed(factor)));
                continue;
            }
            Order::Answer(manner) => {
                if let Some(work) = orders.question.work.clone() {
                    orders.work(work.given(manner));
                }
                continue;
            }
            Order::Equip(asked) => {
                orders.equips.write(SendEquipItem(asked));
                nav.tabs.remove(&Group::Slot);
                continue;
            }
            Order::Upkeep(rule) => {
                orders.upkeeps.write(SendSetUpkeep(rule));
                continue;
            }
            Order::Fight(choice) => {
                orders.fights.write(SendFightChoice(choice));
                continue;
            }
            Order::CloseFight(id) => {
                orders.under_way.all.remove(&id);
                orders.battles.now.take_if(|(battle, _)| battle.id == id);
                continue;
            }
            Order::Challenge(asked) => {
                orders.challenges.write(SendChallenge(asked));
                continue;
            }
            Order::Stance(asked) => {
                orders.stances.write(SendStance(asked));
                continue;
            }
            Order::Troop(id, change) => {
                let asked = troops::changed(&orders.troops.0, &facts.people(), id, change);
                orders.musters.write(SendTroop(asked));
                continue;
            }
            // Where the lord stands: no cell to choose.
            Order::Found => {
                orders.founds.write(SendFoundHamlet);
                continue;
            }
            Order::GiveUp => {
                orders.question.asked = None;
                continue;
            }
            Order::Stop(action) => {
                orders.stops.write(SendStopWork(action));
                if matches!(nav.page, Page::StopSite(_)) {
                    nav.page = Page::Overview;
                }
                continue;
            }
            Order::Finish(action) => {
                orders
                    .debug
                    .write(SendDebugTime(DebugTimeMsg::Finish(action)));
                continue;
            }
            _ => {}
        }
        let Some(cell) = inside
            .cell()
            .or(selected.ids.last().map(GridCell::from_hex))
        else {
            continue;
        };
        let chunk_id = chunk_of(&grid, &cell);
        let chosen = chosen.selected_ids().to_vec();
        match *order {
            Order::Come => orders.send_to(&facts, &grid, &chosen, cell),
            Order::Build(building_type) => {
                orders.builds.write(SendActionBuildBuilding {
                    chunk_id,
                    cell,
                    building_type,
                });
            }
            Order::Demolish => {
                orders.demolishes.write(SendDestroyBuilding { cell });
            }
            Order::Craft(recipe) => {
                orders.work(Work::Craft(SendActionCraftResource {
                    chunk_id,
                    cell,
                    recipe_id: recipe.to_string(),
                    quantity: 1,
                    pace: nav.pace(),
                    least: nav.least(),
                    unit_ids: workers(&facts, &chosen, &cell),
                    manner: Manner::Ask,
                }));
            }
            Order::Gather(resource_specific_type) => {
                orders.work(Work::Gather(SendActionHarvestResource {
                    chunk_id,
                    cell,
                    resource_specific_type,
                    unit_ids: workers(&facts, &chosen, &cell),
                    manner: Manner::Ask,
                }));
            }
            Order::Tend => {
                orders.work(Work::Tend(SendTendFields(TendFieldsMsg {
                    chunk_id,
                    cell,
                    unit_ids: workers(&facts, &chosen, &cell),
                    manner: Manner::Ask,
                })));
            }
            Order::Rotate(_) | Order::Unrotate(_) => {
                let Some(field) = facts.world.field(&cell) else { continue };
                let mut rotation = field.rotation.clone();
                match *order {
                    Order::Rotate(id) => rotation.push(id),
                    Order::Unrotate(i) if i < rotation.len() => drop(rotation.remove(i)),
                    _ => {}
                }
                orders.rotations.write(SendSetRotation(SetRotationMsg { cell, rotation }));
                // The page stays open: there may be more to change.
                continue;
            }
            Order::Protect(what) => {
                orders.guards.write(SendProtect(ProtectMsg { cell, what }));
            }
            Order::Explore => {
                orders.explores.write(SendActionExplore {
                    cell,
                    radius: EXPLORED_RADIUS,
                });
            }
            Order::Street
            | Order::EraseStreet
            | Order::Fields
            | Order::Train(_)
            | Order::Guard(_)
            | Order::Dissolve
            | Order::Speed(_)
            | Order::Stop(_)
            | Order::Finish(_)
            | Order::Answer(_)
            | Order::Equip(_)
            | Order::Upkeep(_)
            | Order::Fight(_)
            | Order::CloseFight(_)
            | Order::Challenge(_)
            | Order::Stance(_)
            | Order::Troop(..)
            | Order::Found
            | Order::GiveUp => {}
        }
        nav.page = Page::Overview;
    }
}

/// After « Déplacer », the next cell touched is where the chosen people go. A right click on the
/// map sends them there at once.
pub(super) fn send_people(
    mouse: Res<ButtonInput<MouseButton>>,
    facts: Facts,
    grid: Res<GridConfig>,
    selected: Res<SelectedHexes>,
    chosen: Res<UnitSelectionState>,
    pointed: Res<crate::grid::input::handlers::PointedCell>,
    mut nav: ResMut<Nav>,
    mut orders: Orders,
) {
    let asked = nav.moving && selected.is_changed() && !selected.is_added();
    let target = if asked {
        nav.moving = false;
        selected.ids.last().map(GridCell::from_hex)
    } else if mouse.just_pressed(MouseButton::Right) {
        pointed.0
    } else {
        None
    };
    if let Some(cell) = target {
        orders.send_to(&facts, &grid, chosen.selected_ids(), cell);
    }
}

impl Orders<'_> {
    /// Order a work, and keep it in case the server asks something about it.
    fn work(&mut self, work: Work) {
        match work.clone() {
            Work::Craft(order) => {
                self.crafts.write(order);
            }
            Work::Gather(order) => {
                self.gathers.write(order);
            }
            Work::Train(order) => {
                self.trainings.write(order);
            }
            Work::Tend(order) => {
                self.farms.write(order);
            }
            Work::Guard(order) => {
                self.rounds.write(order);
            }
        }
        *self.question = Question { work: Some(work), asked: None };
    }

    fn send_to(&mut self, facts: &Facts, grid: &GridConfig, people: &[u64], cell: GridCell) {
        let away = |id: &&u64| {
            facts
                .units
                .get_unit(**id)
                .is_none_or(|u| u.current_cell != cell)
        };
        for unit_id in people.iter().filter(away) {
            self.moves.write(SendActionMoveUnit {
                unit_id: *unit_id,
                chunk_id: chunk_of(grid, &cell),
                cell,
            });
        }
    }
}

/// The chosen people who are on the cell, or else everyone free there.
pub(super) fn workers(facts: &Facts, chosen: &[u64], cell: &GridCell) -> Vec<u64> {
    let mut there = facts.people();
    there.retain(|person| person.cell == *cell);
    if there.iter().any(|person| chosen.contains(&person.id)) {
        there.retain(|person| chosen.contains(&person.id));
    } else {
        there.retain(|person| person.task.is_none());
    }
    there.into_iter().map(|person| person.id).collect()
}

pub fn chunk_of(grid: &GridConfig, cell: &GridCell) -> TerrainChunkId {
    let center = grid.layout.hex_to_world_pos(cell.to_hex());
    TerrainChunkId {
        x: (center.x / CHUNK_SIZE.x).floor() as i32,
        y: (center.y / CHUNK_SIZE.y).floor() as i32,
    }
}

/// Ask what people carry when a screen is about to show it.
pub(super) fn ask_stock(
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    chosen: Res<UnitSelectionState>,
    nav: Res<Nav>,
    facts: Facts,
    mut asks: MessageWriter<SendRequestInventory>,
    mut last: Local<Option<(GameView, Page, Option<u64>, Option<u64>, bool)>>,
) {
    let lord = facts.player.lord.as_ref().map(|lord| lord.id);
    let todo = *overlay.get() == Overlay::Todo;
    let now = (*view.get(), nav.page, chosen.primary(), lord, todo);
    let before = last.replace(now);
    if before == Some(now) {
        return;
    }
    let people = match now.0 {
        GameView::Production => facts.people().iter().map(|person| person.id).collect(),
        GameView::People => Vec::from_iter(
            lord.filter(|id| Some(*id) != now.2)
                .into_iter()
                .chain(now.2),
        ),
        GameView::Encyclopedia => Vec::from_iter(lord),
        _ if now.1 != Page::Overview || todo => Vec::from_iter(lord),
        // On arriving: the alerts are about it.
        _ if before.is_none_or(|before| before.3 != lord) => Vec::from_iter(lord),
        _ => vec![],
    };
    asks.write_batch(
        people
            .into_iter()
            .map(|unit_id| SendRequestInventory { unit_id }),
    );
}
