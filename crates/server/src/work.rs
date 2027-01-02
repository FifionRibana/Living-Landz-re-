//! Work: crafting, harvesting, learning a trade.
//!
//! An order repeats by itself, until another one replaces it or something is missing. Between two
//! rounds, people stay tied to the finished action: that is how the next one finds them, even
//! after the server stopped.

use std::collections::HashSet;

use shared::goods::{Making, Pile, building_level, masterwork, mean, share_tools, stars};
use shared::grid::GridCell;
use shared::people::{
    Master, Skill, StressLevel, Trait, settings, speed_at_work,
};
use shared::protocol::messages::EquipItemMsg;
use shared::wildlife::{HUNT_LUCK, HUNT_REACH};
use sqlx::PgConnection;
use shared::protocol::people::LifeEvent;
pub use shared::protocol::people::WorkOrder as Order;
use shared::{
    ResourceSpecificTypeEnum, ActionBaseData, ActionData, ActionSpecificTypeEnum, ActionStatusEnum, ActionTypeEnum,
    BuildingData, BuildingTypeEnum, EquipmentSlotEnum,
    CraftResourceAction, FarmAction, HarvestResourceAction, HarvestYield, Manner, ProfessionEnum, Recipe,
    SpecificAction, TerrainChunkId, TrainUnitAction,
    trainable_professions,
};

use crate::action_processor::{ActionInfo, ActionProcessor};
use crate::database::tables::{
    Goods, Made, Part, Place, Worker, equip, feel, hold, load_workers, practise, remember, stock,
    stores, take, tools, transfer, wear_out,
};
use crate::networking::server::bridge::BridgeEvent;
use crate::units::PortraitGenerator;

/// The language of the messages.
pub(crate) const FRENCH: i16 = 1;
const MS_PER_HOUR: f64 = 3_600_000.0;

/// Where an order is carried out, and for whom.
#[derive(Debug, Clone, Copy)]
pub struct Post {
    pub player_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
}

/// The skill whose works are done with a hammer.
const HAMMERED: &str = "smithing";

/// What an animal may give, in the order it is told.
const LOOT: [&str; 5] = ["meat", "hide", "pelt", "antler", "ivory"];

/// What an order comes to, once everything is checked.
pub(crate) struct Plan {
    pub name: String,
    /// Each with the tool they take for it.
    pub workers: Vec<Worker>,
    pub lord: u64,
    /// Real hours, before the factor of the development mode.
    pub hours: f64,
    pub action: SpecificAction,
    pub action_type: ActionTypeEnum,
    pub specific_type: ActionSpecificTypeEnum,
    /// Who learns what, and from whom.
    pub lesson: Option<(Worker, ProfessionEnum, i16, Option<Worker>)>,
}

/// The most skilled of them: the one whose hand is seen in the result.
pub(crate) fn best_at<'a>(workers: &'a [Worker], skill: &Skill) -> Option<&'a Worker> {
    workers.iter().max_by(|a, b| a.knowledge(skill).total_cmp(&b.knowledge(skill)))
}

/// What the most skilled knows.
pub(crate) fn best_of(workers: &[Worker], skill: &Skill) -> f64 {
    best_at(workers, skill).map_or(0.0, |worker| worker.knowledge(skill))
}

/// As it is felt, for a work done with this kind of tool.
pub(crate) fn tool_of(worker: &Worker, kind: i32) -> Option<f64> {
    let tool = worker.tool.filter(|tool| tool.item == kind && tool.condition > 0.0);
    tool.map(|tool| tool.value())
}

/// How fast they go together, each with the tool in hand: 1 = one craftsman of level 7.
pub(crate) fn speed_of(workers: &[Worker], skill: &Skill) -> f64 {
    let speed = |one: &Worker| {
        let (level, tool) = (one.knowledge(skill), one.tool.map(|tool| tool.value()));
        let (character, team) = (one.around.character, workers.len() > 1);
        speed_at_work(level, tool, &one.condition, character, team, one.teaches) * one.pace()
    };
    workers.iter().map(speed).sum()
}

/// Hours until all of them are rested.
fn rest_of<'a>(workers: impl IntoIterator<Item = &'a Worker>) -> f64 {
    let hours = |one: &Worker| one.condition.rest_hours(&one.now(), &one.around);
    workers.into_iter().map(hours).fold(0.0, f64::max)
}

/// "6 h", "40 min", "3 jours".
fn span(hours: f64) -> String {
    match hours {
        h if h < 1.0 => format!("{:.0} min", (h * 60.0).ceil()),
        h if h < 48.0 => format!("{:.0} h", h.ceil()),
        h => format!("{:.0} jours", (h / 24.0).ceil()),
    }
}

/// "2,4": levels as people read them. Always rounded down, so as not to promise.
fn shown(level: f64) -> String {
    format!("{:.1}", (level * 10.0).floor() / 10.0).replace('.', ",")
}

pub(crate) fn failed(error: impl std::fmt::Display) -> String {
    tracing::error!("Work: {error}");
    "Erreur du serveur".into()
}

impl ActionProcessor {
    /// Carry out an order of a player, in place of what these people were doing.
    pub async fn order_work(&self, post: Post, order: Order, unit_ids: Vec<u64>, manner: Manner) {
        if let Err(reason) = self.receive_order(post, order, &unit_ids, manner).await {
            self.bridge_sender.send(BridgeEvent::SendActionError {
                player_id: post.player_id,
                reason,
            });
        }
    }

    /// Tired people do not start without the player knowing it, and those at their wits' end may
    /// refuse. Then nothing starts, and the player is asked.
    async fn receive_order(
        &self,
        post: Post,
        order: Order,
        unit_ids: &[u64],
        manner: Manner,
    ) -> Result<(), String> {
        let plan = self.plan_work(post, order, unit_ids).await?;
        let tired: Vec<&Worker> =
            plan.workers.iter().filter(|one| one.condition.needs_rest()).collect();
        let ask = |refused, lines| {
            let player_id = post.player_id;
            self.bridge_sender.send(BridgeEvent::SendOrderQuestion { player_id, refused, lines });
        };
        match manner {
            Manner::Ask if !tired.is_empty() => {
                ask(false, self.describe_tired(&tired));
                return Ok(());
            }
            Manner::Ask | Manner::AfterRest => {}
            Manner::Now => {
                let refusal = |one: &Worker| one.condition.refusal(one.around.character);
                let refusing: Vec<String> = plan
                    .workers
                    .iter()
                    .filter(|one| rand::random::<f64>() < refusal(one))
                    .map(|one| format!("{} refuse : son stress est à {:.0}", one.name, one.condition.stress))
                    .collect();
                if !refusing.is_empty() {
                    ask(true, refusing);
                    return Ok(());
                }
            }
            Manner::Insist => {
                for one in &tired {
                    let mut after = one.condition;
                    after.shock(settings::INSISTING, &one.now(), &one.around);
                    sqlx::query("UPDATE units.unit_derived_stats SET stress = $2 WHERE unit_id = $1")
                        .bind(one.id as i64)
                        .bind(after.stress)
                        .execute(&self.db_tables.pool)
                        .await
                        .map_err(failed)?;
                }
            }
        }
        let forced = matches!(manner, Manner::Now | Manner::Insist) && !tired.is_empty();
        self.leave_work(unit_ids).await;
        sqlx::query("UPDATE units.unit_derived_stats SET task_since = now() WHERE unit_id = ANY($1)")
            .bind(unit_ids.iter().map(|&id| id as i64).collect::<Vec<_>>())
            .execute(&self.db_tables.pool)
            .await
            .map_err(failed)?;
        if !forced && !tired.is_empty() {
            // Written as a round already over: the next one comes after the rest.
            let info = self.write_round(post, &plan, unit_ids, ActionStatusEnum::Completed, false);
            let info = info.await?;
            return self.rest(info, &plan.workers).await;
        }
        self.start_work(post, plan, unit_ids, forced).await
    }

    /// Begin a round.
    pub(crate) async fn start_work(
        &self,
        post: Post,
        plan: Plan,
        unit_ids: &[u64],
        forced: bool,
    ) -> Result<(), String> {
        if let Some((pupil, trade, skill, master)) = &plan.lesson {
            self.begin_lesson(post.player_id, pupil, *trade, *skill, master.as_ref()).await?;
        }
        self.set_resting(unit_ids, false).await?;
        self.take_tools(post.player_id, &plan).await?;
        let status = ActionStatusEnum::Pending;
        let info = self.write_round(post, &plan, unit_ids, status, forced).await?;
        self.send_status(&info);
        self.add_action(info).await;
        Ok(())
    }

    /// What a work is done with, or nothing for a lesson.
    pub(crate) fn tool_for(&self, order: Order) -> Option<i32> {
        match order {
            Order::Craft { recipe, .. } => {
                self.tool_of_craft(self.skill(self.recipe(recipe).ok()?.required_skill_id).ok()?)
            }
            Order::Harvest(resource) => {
                let yields = self.game_state.harvest_yields_for(resource.to_id());
                yields.first()?.required_tool_item_id.or_else(|| self.named("tools"))
            }
            Order::Tend => self.named("tools"),
            Order::Train(_) | Order::Guard => None,
        }
    }

    pub(crate) fn tool_of_craft(&self, skill: &Skill) -> Option<i32> {
        self.named(if skill.slug == HAMMERED { "hammer" } else { "tools" })
    }

    fn named(&self, item: &str) -> Option<i32> {
        self.game_state.item_by_slug(item).map(|item| item.id)
    }

    /// The most skilled first, each takes the best tool left for this work. Nothing is written.
    pub(crate) async fn choose_tools(
        &self,
        lord: u64,
        kind: i32,
        skill: &Skill,
        workers: &mut [Worker],
    ) -> Result<(), String> {
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let there = tools(&mut db, lord, kind).await.map_err(failed)?;
        let mut order: Vec<&mut Worker> = workers.iter_mut().collect();
        order.sort_by(|a, b| b.knowledge(skill).total_cmp(&a.knowledge(skill)));
        let ids: Vec<u64> = order.iter().map(|one| one.id).collect();
        for (worker, tool) in order.into_iter().zip(share_tools(&ids, &there)) {
            worker.tool = tool;
        }
        Ok(())
    }

    /// Everyone takes in hand the tool chosen for this round.
    async fn take_tools(&self, player_id: u64, plan: &Plan) -> Result<(), String> {
        let taken = plan.workers.iter().filter_map(|one| Some((one, one.tool?)));
        let taken: Vec<_> = taken.filter(|(one, tool)| tool.holder != Some(one.id)).collect();
        if plan.action_type == ActionTypeEnum::TrainUnit || taken.is_empty() {
            return Ok(());
        }
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        hold(&mut tx, &[Place::Person(plan.lord)]).await.map_err(failed)?;
        for (one, tool) in taken {
            let hand = EquipmentSlotEnum::MainHand;
            equip(&mut tx, one.id, hand, Some(tool.id), false).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        self.show_stock(player_id, plan.lord).await;
        Ok(())
    }

    /// The player gives an object of the domain to someone, or takes back what they have there.
    pub async fn equip(&self, player_id: u64, asked: EquipItemMsg) {
        if let Err(reason) = self.try_equip(player_id, asked).await {
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
    }

    async fn try_equip(&self, player_id: u64, asked: EquipItemMsg) -> Result<(), String> {
        let EquipItemMsg { unit_id, slot, instance_id } = asked;
        let lord = self.find_lord_unit_id(player_id).await?.ok_or("Aucun seigneur trouvé")?;
        if !self.db_tables.units.belongs_to(unit_id, player_id).await {
            return Err("Cette personne n'est pas à votre service".into());
        }
        self.check_here(&[unit_id]).await?;
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        if let Some(instance) = instance_id {
            let item: Option<i32> = sqlx::query_scalar(
                "SELECT item_id FROM resources.item_instances WHERE id = $1 AND owner_unit_id = $2",
            )
            .bind(instance as i64)
            .bind(lord as i64)
            .fetch_optional(&mut *tx)
            .await
            .map_err(failed)?;
            let item = item.and_then(|item| self.game_state.item(item));
            if !item.is_some_and(|item| item.wears && item.can_equip_in_slot(slot)) {
                return Err("Cet objet ne se porte pas là".into());
            }
        }
        equip(&mut tx, unit_id, slot, instance_id, true).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        self.show_stock(player_id, lord).await;
        Ok(())
    }

    /// Write a round in the database, with its people tied to it.
    async fn write_round(
        &self,
        post: Post,
        plan: &Plan,
        unit_ids: &[u64],
        status: ActionStatusEnum,
        forced: bool,
    ) -> Result<ActionInfo, String> {
        let start_time = now();
        let duration_ms = self.dev_config.apply_speed((plan.hours * MS_PER_HOUR) as u64);
        let completion_time = start_time + duration_ms / 1000;
        let base_data = ActionBaseData {
            player_id: post.player_id,
            chunk: post.chunk_id,
            cell: post.cell,
            action_type: plan.action_type,
            action_specific_type: plan.specific_type,
            start_time,
            duration_ms,
            completion_time,
            status,
        };
        let action_data = ActionData {
            base_data,
            specific_data: plan.action.clone(),
        };
        let action_id = self.db_tables.actions.add_scheduled_action(&action_data).await?;
        sqlx::query("UPDATE actions.scheduled_actions SET work_hours = $2, forced = $3 WHERE id = $1")
            .bind(action_id as i64)
            .bind(plan.hours)
            .bind(forced)
            .execute(&self.db_tables.pool)
            .await
            .map_err(failed)?;
        self.db_tables.units.set_units_working_on(unit_ids, action_id).await?;
        Ok(ActionInfo {
            action_id,
            player_id: post.player_id,
            chunk_id: post.chunk_id,
            cell: post.cell,
            action_type: plan.action_type,
            status,
            start_time,
            duration_ms,
            completion_time,
            name: Some(plan.name.clone()),
            forced,
            unit_ids: unit_ids.to_vec(),
            field: match &plan.action {
                SpecificAction::Farm(task) => Some(task.cell),
                _ => None,
            },
        })
    }

    // ---------- Rest ----------

    /// Count what their hours, at work or not, did to these people.
    pub(crate) async fn feel(&self, unit_ids: &[u64]) -> Result<(), String> {
        let mut db = self.db_tables.pool.begin().await.map_err(failed)?;
        feel(&mut db, unit_ids, self.dev_config.speed_factor()).await.map_err(failed)?;
        db.commit().await.map_err(failed)
    }

    async fn set_resting(&self, unit_ids: &[u64], resting: bool) -> Result<(), String> {
        let ids: Vec<i64> = unit_ids.iter().map(|&id| id as i64).collect();
        sqlx::query("UPDATE units.unit_derived_stats SET resting = $2 WHERE unit_id = ANY($1)")
            .bind(&ids)
            .bind(resting)
            .execute(&self.db_tables.pool)
            .await
            .map_err(failed)?;
        Ok(())
    }

    /// People tied to a finished round rest, all together, before the next one.
    async fn rest(&self, info: ActionInfo, workers: &[Worker]) -> Result<(), String> {
        let rest = self.dev_config.apply_speed((rest_of(workers) * MS_PER_HOUR) as u64);
        // Rounded up, so as not to wake them just before the end.
        self.rest_until(info, now() + rest / 1000 + 1).await
    }

    pub(crate) async fn rest_until(&self, mut info: ActionInfo, until: u64) -> Result<(), String> {
        self.set_resting(&info.unit_ids, true).await?;
        info.status = ActionStatusEnum::Resting;
        info.start_time = now();
        info.duration_ms = until.saturating_sub(info.start_time) * 1000;
        info.completion_time = until;
        self.send_status(&info);
        self.add_action(info).await;
        Ok(())
    }

    /// What the player reads before choosing to let people rest or not.
    fn describe_tired(&self, tired: &[&Worker]) -> Vec<String> {
        let mut lines: Vec<String> = tired
            .iter()
            .map(|one| {
                let condition = one.condition;
                let slower = 100.0 * (1.0 - condition.speed());
                let slower = if slower < 1.0 {
                    String::new()
                } else {
                    format!(", {slower:.0} % plus lent")
                };
                let level = StressLevel::of(condition.stress);
                let risk = match level {
                    _ if level.refusal(one.around.character) == 0.0 => "",
                    StressLevel::Worn => ", peut refuser (une fois sur cinq)",
                    StressLevel::Crisis => ", peut refuser (une fois sur deux)",
                    _ => "",
                };
                format!(
                    "{} : fatigue {:.0}, stress {:.0}{slower}{risk}",
                    one.name, condition.fatigue, condition.stress,
                )
            })
            .collect();
        let hours = rest_of(tired.iter().copied()) / self.dev_config.speed_factor() as f64;
        lines.push(format!("Repos nécessaire : {}", span(hours)));
        lines
    }

    /// Check an order and count its time. The error is what the player reads.
    pub(crate) async fn plan_work(
        &self,
        post: Post,
        order: Order,
        unit_ids: &[u64],
    ) -> Result<Plan, String> {
        let lord = self.find_lord_unit_id(post.player_id).await?;
        let lord = lord.ok_or("Aucun seigneur trouvé")?;
        if !self.db_tables.units.are_on_cell(unit_ids, &post.cell).await {
            return Err("Personne n'est sur place pour y travailler".into());
        }
        for &unit_id in unit_ids {
            if !self.db_tables.units.belongs_to(unit_id, post.player_id).await {
                return Err("Cette personne n'est pas à votre service".into());
            }
        }

        self.check_here(unit_ids).await?;

        let building = self.db_tables.buildings.get_building_type_at_cell(&post.cell).await?;
        let standing = self.db_tables.buildings.load_on(&post.cell).await?;
        let standing = building.and(standing);
        let ease = ease_of(standing.as_ref());
        if ease == 0.0 && order != Order::Guard {
            return Err("Ce bâtiment est fermé : il faut d'abord le réparer".into());
        }
        // No street leads there: people work, but less well.
        let ease = ease * self.ease_of_way(standing.as_ref()).await?;
        let lines = standing.map(|standing| standing.production_lines());
        {
            let actions = self.active_actions.read().await;
            let concerns = |a: &ActionInfo| a.unit_ids.iter().any(|id| unit_ids.contains(id));
            if actions.values().any(|a| !a.action_type.is_work() && concerns(a)) {
                return Err("Quelqu'un est déjà occupé".into());
            }
            // What these people leave behind makes room.
            let stays = |a: &ActionInfo| a.unit_ids.iter().any(|id| !unit_ids.contains(id));
            // An apprentice stands beside the workshop's lines, and takes none. Nor do those in the
            // fields, nor a repair, which must not keep the player from ordering something.
            let on_a_line = |a: &ActionInfo| {
                matches!(a.action_type, ActionTypeEnum::CraftResource | ActionTypeEnum::HarvestResource)
            };
            let taken = actions
                .values()
                .filter(|a| a.cell == post.cell && on_a_line(a) && a.is_active())
                .filter(|a| a.unit_ids.is_empty() || stays(a))
                .count();
            if let Some(lines) = lines
                && !matches!(order, Order::Train(_) | Order::Tend | Order::Guard)
                && taken >= lines
            {
                return Err(format!(
                    "Toutes les lignes de production sont occupées ({taken}/{lines})"
                ));
            }
        }

        self.feel(unit_ids).await?;
        let catalogue = &self.game_state.people;
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let mut workers = load_workers(&mut db, catalogue, unit_ids).await.map_err(failed)?;
        drop(db);
        if let Some(one) = workers.iter().find(|one| one.pace() == 0.0) {
            return Err(format!("{} garde le lit : blessure grave", one.name));
        }
        let tool = self.tool_for(order);
        let Post { player_id, chunk_id, cell } = post;

        match order {
            Order::Guard => {
                let hours = self.next_guard(player_id, unit_ids).await?;
                let hours = hours.ok_or("Vos terres sont gardées pour l'instant")?;
                Ok(Plan {
                    name: "Garde des terres".into(),
                    hours: hours / workers.iter().map(Worker::pace).sum::<f64>(),
                    action: SpecificAction::Guard,
                    action_type: ActionTypeEnum::Guard,
                    specific_type: ActionSpecificTypeEnum::Guard,
                    lesson: None,
                    workers,
                    lord,
                })
            }
            Order::Tend => {
                if building != Some(BuildingTypeEnum::Ferme) {
                    return Err("Les champs se travaillent depuis une ferme".into());
                }
                let chore = self.next_chore(cell, unit_ids).await?;
                let chore = chore.ok_or("Les champs de cette ferme n'ont besoin de rien pour l'instant")?;
                let skill = self.farming_skill()?;
                if let Some(kind) = tool {
                    self.choose_tools(lord, kind, skill, &mut workers).await?;
                }
                Ok(Plan {
                    name: chore.name,
                    hours: chore.hours / speed_of(&workers, skill) / ease,
                    action: SpecificAction::Farm(FarmAction { cell: chore.cell, task: chore.task }),
                    action_type: ActionTypeEnum::Farm,
                    specific_type: ActionSpecificTypeEnum::Farm,
                    lesson: None,
                    workers,
                    lord,
                })
            }
            Order::Craft { recipe, quantity, pace, least } => {
                let recipe = self.recipe(recipe)?;
                if recipe.required_building_type_id.is_some_and(|needed| {
                    building.map(|kind| kind.to_id()) != Some(needed)
                }) {
                    return Err("Ce travail demande un autre bâtiment".into());
                }
                self.check_ingredients(lord, recipe, quantity, least).await?;
                let skill = self.skill(recipe.required_skill_id)?;
                let best = best_of(&workers, skill);
                if best < f64::from(recipe.required_skill_level) {
                    return Err(format!(
                        "Il faut le niveau {} en {} : le meilleur sur place est à {}",
                        recipe.required_skill_level,
                        self.skill_name(skill.id),
                        shown(best),
                    ));
                }
                if let Some(kind) = tool {
                    self.choose_tools(lord, kind, skill, &mut workers).await?;
                }
                let seconds = f64::from(recipe.craft_duration_seconds)
                    * f64::from(quantity)
                    * pace.rule().time
                    * (1.0 + self.lost_to_market(cell).await?);
                Ok(Plan {
                    name: self.game_state.item_name(recipe.result_item_id, FRENCH),
                    hours: seconds / 3600.0 / speed_of(&workers, skill) / ease,
                    action: SpecificAction::CraftResource(CraftResourceAction {
                        player_id,
                        recipe_id: recipe.id.to_string(),
                        chunk_id,
                        cell,
                        quantity,
                        pace,
                        least,
                    }),
                    action_type: ActionTypeEnum::CraftResource,
                    specific_type: ActionSpecificTypeEnum::CraftResource,
                    lesson: None,
                    workers,
                    lord,
                })
            }
            Order::Harvest(resource) => {
                let yields = self.game_state.harvest_yields_for(resource.to_id());
                let first = yields.first().ok_or("Il n'y a rien à récolter ici")?;
                let skill = self.skill(first.skill_id)?;
                let hunts = resource == ResourceSpecificTypeEnum::Game;
                if hunts && self.wilds.lock().await.game_near(&self.game_state.species, cell).is_none() {
                    return Err(format!("Il n'y a pas de gibier à moins de {HUNT_REACH} cases"));
                }
                if let Some(kind) = tool {
                    self.choose_tools(lord, kind, skill, &mut workers).await?;
                }
                let item = self.game_state.item_name(first.result_item_id, FRENCH);
                Ok(Plan {
                    name: if hunts { "Chasse".into() } else { item },
                    hours: f64::from(first.duration_seconds) / 3600.0 / speed_of(&workers, skill) / ease,
                    action: SpecificAction::HarvestResource(HarvestResourceAction {
                        player_id,
                        chunk_id,
                        cell,
                        resource_specific_type: resource,
                    }),
                    action_type: ActionTypeEnum::HarvestResource,
                    specific_type: ActionSpecificTypeEnum::HarvestResource,
                    lesson: None,
                    workers,
                    lord,
                })
            }
            Order::Train(target_profession) => {
                let [pupil] = workers.as_slice() else {
                    return Err("On forme une personne à la fois".into());
                };
                // Someone may also practise the trade they already have.
                if target_profession != pupil.profession
                    && !trainable_professions(&pupil.profession).contains(&target_profession)
                {
                    return Err(format!(
                        "{} ne peut pas encore apprendre ce métier",
                        pupil.name
                    ));
                }
                let skill = self.skill(catalogue.trade(target_profession.to_id()).main)?;
                let master = self.find_master(post, pupil, skill).await?;
                Ok(Plan {
                    name: target_profession.to_name_fr().into(),
                    hours: settings::TRAINING_HOURS / ease,
                    action: SpecificAction::TrainUnit(TrainUnitAction {
                        player_id,
                        unit_id: pupil.id,
                        chunk_id,
                        cell,
                        target_profession,
                    }),
                    action_type: ActionTypeEnum::TrainUnit,
                    specific_type: ActionSpecificTypeEnum::TrainUnit,
                    lesson: Some((pupil.clone(), target_profession, skill.id, master)),
                    workers,
                    lord,
                })
            }
        }
    }

    pub(crate) fn recipe(&self, id: i32) -> Result<&Recipe, String> {
        self.game_state.get_recipe(id).ok_or_else(|| "Recette inconnue".into())
    }

    pub(crate) fn skill(&self, id: Option<i16>) -> Result<&Skill, String> {
        id.and_then(|id| self.game_state.people.skills.get(&id))
            .ok_or_else(|| "Aucune compétence ne correspond à ce travail".into())
    }

    fn skill_name(&self, id: i16) -> String {
        self.game_state
            .get_translation("skill", i32::from(id), "name", FRENCH)
            .unwrap_or_else(|| self.game_state.people.skills[&id].slug.clone())
    }

    async fn check_ingredients(
        &self,
        lord: u64,
        recipe: &Recipe,
        quantity: u32,
        least: f64,
    ) -> Result<(), String> {
        if self.dev_config.skip_resource_check() || recipe.ingredients.is_empty() {
            return Ok(());
        }
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let places = stores(&mut db, lord).await.map_err(failed)?;
        let stock = stock(&mut db, &places, least).await.map_err(failed)?;
        let missing: Vec<String> = recipe
            .ingredients
            .iter()
            .filter_map(|ingredient| {
                let needed = i64::from(ingredient.quantity) * i64::from(quantity);
                let have = stock.get(&ingredient.item_id).copied().unwrap_or(0);
                let name = self.game_state.item_name(ingredient.item_id, FRENCH);
                (have < needed).then(|| format!("{name} ({have}/{needed})"))
            })
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            let asked = match least {
                0.0 => String::new(),
                _ => format!(", de {} étoiles au moins", stars(least as f32)),
            };
            Err(format!("Il manque : {}{asked}", missing.join(", ")))
        }
    }

    // ---------- The end of a round ----------

    /// Everything a finished round changes, all or nothing: goods, hours, status. People stay tied
    /// to it for the next round.
    pub(crate) async fn finish_work(&self, info: &ActionInfo) -> Result<(), String> {
        if info.action_type == ActionTypeEnum::Repair {
            return self.finish_repair(info).await;
        }
        if info.action_type == ActionTypeEnum::Guard {
            return self.finish_guard(info).await;
        }
        let catalogue = &self.game_state.people;
        let order = self.load_order(info).await?;
        let lord = self.find_lord_unit_id(info.player_id).await?.ok_or("Aucun seigneur trouvé")?;
        let standing = self.db_tables.buildings.load_on(&info.cell).await?;
        let workshop = workshop_quality(standing.as_ref());
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        let lords = Place::Person(lord);
        hold(&mut tx, &[lords]).await.map_err(failed)?;
        // Before the status changes: until now, they were at work.
        let places = stores(&mut tx, lord).await.map_err(failed)?;
        let speed = self.dev_config.speed_factor();
        feel(&mut tx, &info.unit_ids, speed).await.map_err(failed)?;
        let hours: f64 = sqlx::query_scalar(
            "UPDATE actions.scheduled_actions SET status_id = $2 WHERE id = $1 RETURNING work_hours",
        )
        .bind(info.action_id as i64)
        .bind(ActionStatusEnum::Completed.to_id())
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
        let mut workers = load_workers(&mut tx, catalogue, &info.unit_ids).await.map_err(failed)?;

        let kind = self.tool_for(order);
        let mut master = None;
        let mut masterpieces = Vec::new();
        let mut field = None;
        let mut caught = None;
        let skill = match order {
            Order::Tend => {
                field = self.finish_chore(&mut tx, info, &places, &workers, standing.as_ref(), workshop).await?;
                self.farming_skill()?
            }
            Order::Guard => return Err("Cet ordre n'existe plus".into()),
            Order::Craft { recipe, quantity, pace, least } => {
                let recipe = self.recipe(recipe)?;
                let skill = self.skill(recipe.required_skill_id)?;
                let mut material = settings::ORDINARY_QUALITY;
                let mut parts = Vec::new();
                if !self.dev_config.skip_resource_check() && !recipe.ingredients.is_empty() {
                    let mut qualities = Vec::new();
                    for ingredient in &recipe.ingredients {
                        let item = ingredient.item_id;
                        let needed = ingredient.quantity * quantity as i32;
                        let quality = take(&mut tx, &places, item, needed, least)
                            .await
                            .map_err(failed)?
                            .ok_or_else(|| {
                                let name = self.game_state.item_name(item, FRENCH);
                                format!("Il manque : {name}")
                            })?;
                        qualities.push((needed, quality));
                        parts.push(Part { item, quality: (quality * 10.0).round() / 10.0 });
                    }
                    material = mean(qualities);
                }
                let threshold = f64::from(recipe.required_skill_level);
                let maker = best_at(&workers, skill).ok_or("Personne n'est resté au travail")?;
                let making = Making {
                    // They had the level when they began.
                    level: maker.knowledge(skill).max(threshold),
                    threshold,
                    material,
                    tool: kind.and_then(|kind| tool_of(maker, kind)),
                    workshop,
                    pace,
                };
                let draw = || {
                    let quality = making.quality(maker.around.character, rand::random());
                    quality.unwrap_or_default()
                };
                let item = recipe.result_item_id;
                let count = recipe.result_quantity * quantity as i32;
                if self.game_state.item(item).is_some_and(|item| item.wears) {
                    // One by one: each has its own history, and may be a masterwork.
                    let mut made =
                        Made { maker: (maker.id, maker.name.clone()), parts, masterwork: false };
                    for _ in 0..count {
                        let quality;
                        (quality, made.masterwork) = signed(draw());
                        if made.masterwork {
                            masterpieces.push((maker.id, maker.name.clone(), item, quality));
                        }
                        let goods =
                            Goods::New { item, pile: Pile::fresh(1, quality), made: Some(&made) };
                        transfer(&mut tx, goods, Some(lords)).await.map_err(failed)?;
                    }
                } else {
                    let goods = Goods::New { item, pile: Pile::fresh(count, draw()), made: None };
                    transfer(&mut tx, goods, Some(lords)).await.map_err(failed)?;
                }
                skill
            }
            Order::Harvest(resource) => {
                let yields = self.game_state.harvest_yields_for(resource.to_id());
                let first = yields.first().ok_or("Il n'y a rien à récolter ici")?;
                let skill = self.skill(first.skill_id)?;
                let best = best_at(&workers, skill);
                let character = best.map(|one| one.around.character).unwrap_or_default();
                let making = Making {
                    tool: best.zip(kind).and_then(|(one, kind)| tool_of(one, kind)),
                    workshop,
                    ..gathering(first, best.map_or(0.0, |one| one.knowledge(skill)))
                };
                let chance = rand::random();
                if resource == ResourceSpecificTypeEnum::Game {
                    let making = Making { material: first.material(), ..making };
                    let quality = making.quality(character, chance).unwrap_or_default();
                    caught = self.hunt(&mut tx, info.cell, lords, quality).await?;
                }
                // What a hunter brings back comes from the animal.
                let gathered = yields.iter().filter(|_| resource != ResourceSpecificTypeEnum::Game);
                for found in gathered {
                    let making = Making { material: found.material(), ..making };
                    let quality = making.quality(character, chance).unwrap_or_default();
                    let pile = Pile::fresh(found.base_quantity, quality);
                    let goods = Goods::New { item: found.result_item_id, pile, made: None };
                    transfer(&mut tx, goods, Some(lords)).await.map_err(failed)?;
                }
                skill
            }
            Order::Train(trade) => {
                let taught: Option<(i16, f32, bool)> = sqlx::query_as(
                    "SELECT master_presence, master_level, EXISTS (
                         SELECT FROM units.unit_traits k JOIN units.traits t ON t.id = k.trait_id
                         WHERE k.unit_id = master_id AND t.slug = 'patient')
                     FROM units.mentorships
                     WHERE apprentice_id = ANY($1) AND ended_at IS NULL",
                )
                .bind(info.unit_ids.iter().map(|&id| id as i64).collect::<Vec<_>>())
                .fetch_optional(&mut *tx)
                .await
                .map_err(failed)?;
                master = taught.map(|(presence, level, patient)| Master {
                    presence: i32::from(presence),
                    level: f64::from(level),
                    patient,
                });
                self.skill(catalogue.trade(trade.to_id()).main)?
            }
        };
        for worker in &mut workers {
            practise(&mut tx, catalogue, worker, skill, hours, master).await.map_err(failed)?;
        }
        // What they worked with wears out, and nothing else does.
        let used: Vec<(u64, f64)> = workers
            .iter()
            .filter_map(|one| one.tool.filter(|tool| Some(tool.item) == kind))
            .map(|tool| (tool.id, hours))
            .collect();
        wear_out(&mut tx, &used).await.map_err(failed)?;
        for &(maker, _, item, quality) in &masterpieces {
            let event = LifeEvent::Masterpiece { item, quality };
            remember(&mut tx, maker, event).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;

        for (_, name, item, quality) in masterpieces {
            self.tell_masterpiece(info.player_id, &name, item, quality);
        }
        if let Some(reason) = caught {
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id: info.player_id, reason });
        }
        self.show_fields(field.into_iter().collect());
        self.show_stock(info.player_id, lord).await;
        Ok(())
    }

    /// An outing of hunters: with some luck, an animal of the nearest herd. What it gives goes `to`
    /// the lord. Gives what the player reads.
    async fn hunt(
        &self,
        db: &mut PgConnection,
        from: GridCell,
        to: Place,
        quality: f64,
    ) -> Result<Option<String>, String> {
        if rand::random::<f64>() >= HUNT_LUCK {
            return Ok(None);
        }
        let all = &self.game_state.species;
        let mut wilds = self.wilds.lock().await;
        let Some(herd) = wilds.game_near(all, from) else { return Ok(None) };
        let killed = wilds.kill(all, herd);
        drop(wilds);
        let gains = self.spoils(db, killed, 1, to, quality).await?;
        let name = self.game_state.get_translation("species", killed.into(), "name", FRENCH);
        Ok(Some(format!("La chasse a réussi : {}. {}", name.unwrap_or_default().to_lowercase(), gains.join(", "))))
    }

    /// What dead animals give goes `to` someone. Gives it as the player reads it.
    pub(crate) async fn spoils(
        &self,
        db: &mut PgConnection,
        species: i16,
        animals: u16,
        to: Place,
        quality: f64,
    ) -> Result<Vec<String>, String> {
        let all = &self.game_state.species;
        let mut gains = Vec::new();
        let Some(one) = all.iter().find(|one| one.id == species) else { return Ok(gains) };
        for part in LOOT {
            let Some(&each) = one.params.loot.get(part) else { continue };
            let count = each * i32::from(animals);
            // A hide comes tanned, as it always did.
            let slug = if part == "hide" { "leather" } else { part };
            let Some(item) = self.game_state.item_by_slug(slug) else { continue };
            let goods = Goods::New { item: item.id, pile: Pile::fresh(count, quality), made: None };
            transfer(db, goods, Some(to)).await.map_err(failed)?;
            gains.push(format!("{count} × {}", self.game_state.item_name(item.id, FRENCH).to_lowercase()));
        }
        Ok(gains)
    }

    pub(crate) fn tell_masterpiece(&self, player_id: u64, name: &str, item: i32, quality: f64) {
        let item = self.game_state.item_name(item, FRENCH);
        let reason = format!("{name} signe un chef-d'œuvre : {item}, qualité {quality:.0}");
        self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
    }

    /// The next round of a finished action, with those who are still tied to it.
    pub(crate) async fn repeat_work(&self, info: &ActionInfo) {
        let tied = self.db_tables.units.working_on(info.action_id).await.unwrap_or_default();
        if tied.is_empty() {
            return;
        }
        let post = Post {
            player_id: info.player_id,
            chunk_id: info.chunk_id,
            cell: info.cell,
        };
        let next = match info.action_type {
            ActionTypeEnum::Repair => self.after_repair(info, post, &tied).await,
            // Farmers wait for the fields to need them, and nobody has to know.
            ActionTypeEnum::Farm if matches!(self.next_chore(post.cell, &tied).await, Ok(None)) => {
                return self.free(info.player_id, &tied).await;
            }
            ActionTypeEnum::Guard if matches!(self.next_guard(post.player_id, &tied).await, Ok(None)) => {
                return self.free(info.player_id, &tied).await;
            }
            _ => self.next_round(info, post, &tied, true).await,
        };
        if let Err(reason) = next {
            self.free(info.player_id, &tied).await;
            self.stopped(info, &reason);
        }
    }

    /// `repairs`: something may be repaired first.
    pub(crate) async fn next_round(
        &self,
        info: &ActionInfo,
        post: Post,
        tied: &[u64],
        repairs: bool,
    ) -> Result<(), String> {
        let order = self.load_order(info).await?;
        let plan = self.plan_work(post, order, tied).await?;
        let stops = |one: &Worker| {
            one.condition.needs_rest() && !one.around.character.refuses_rest(rand::random())
        };
        if !info.forced && plan.workers.iter().any(stops) {
            let info = ActionInfo {
                name: Some(plan.name),
                unit_ids: tied.to_vec(),
                ..info.clone()
            };
            return self.rest(info, &plan.workers).await;
        }
        if repairs && self.repair_between(info.action_id, order, post, tied).await? {
            return Ok(());
        }
        self.start_work(post, plan, tied, info.forced).await
    }

    /// Tell the player why a work goes no further.
    pub(crate) fn stopped(&self, info: &ActionInfo, reason: &str) {
        let name = info.name.as_deref().unwrap_or("Le travail");
        self.bridge_sender.send(BridgeEvent::SendActionError {
            player_id: info.player_id,
            reason: format!("{name} : le travail s'arrête. {reason}"),
        });
    }

    async fn load_order(&self, info: &ActionInfo) -> Result<Order, String> {
        let actions = &self.db_tables.actions;
        let id = info.action_id;
        let order = match info.action_type {
            ActionTypeEnum::CraftResource => {
                actions.load_craft_data(id).await?.and_then(|(recipe, quantity, pace, least)| {
                    let recipe = self.game_state.find_recipe(&recipe)?.id;
                    Some(Order::Craft { recipe, quantity, pace, least })
                })
            }
            ActionTypeEnum::HarvestResource => {
                actions.load_harvest_data(id).await?.map(|(_, resource)| Order::Harvest(resource))
            }
            ActionTypeEnum::Farm => Some(Order::Tend),
            ActionTypeEnum::Guard => Some(Order::Guard),
            _ => actions.load_train_unit_data(id).await?.map(|(_, trade)| Order::Train(trade)),
        };
        order.ok_or_else(|| "Cet ordre n'existe plus".into())
    }

    // ---------- Leaving ----------

    /// Take people away from their work. A work without anyone left is cancelled; the others go
    /// on, and the next round counts without them.
    pub async fn leave_work(&self, unit_ids: &[u64]) {
        // While they are still tied to it: those hours count.
        if let Err(e) = self.feel(unit_ids).await {
            tracing::error!("Failed to count the hours of {unit_ids:?}: {e}");
        }
        let leaving: HashSet<u64> = unit_ids.iter().copied().collect();
        let mut actions = self.active_actions.write().await;
        for info in actions.values_mut() {
            let concerned = info.unit_ids.iter().any(|id| leaving.contains(id));
            if !info.action_type.is_work() || !concerned {
                continue;
            }
            info.unit_ids.retain(|id| !leaving.contains(id));
            if info.unit_ids.is_empty() {
                info.status = ActionStatusEnum::Cancelled;
                let actions = &self.db_tables.actions;
                if let Err(e) = actions.update_action_status(info.action_id, info.status).await {
                    tracing::error!("Failed to cancel action {}: {e}", info.action_id);
                }
            }
            self.send_status(info);
            self.free(info.player_id, unit_ids).await;
        }
        actions.retain(|_, info| info.status != ActionStatusEnum::Cancelled);
    }

    /// The player stops a work.
    pub async fn stop_work(&self, player_id: u64, action_id: u64) {
        let mine = {
            let actions = self.active_actions.read().await;
            actions.get(&action_id).filter(|info| info.player_id == player_id).cloned()
        };
        let Some(info) = mine else { return };
        if info.action_type.is_work() {
            self.leave_work(&info.unit_ids).await;
        } else if info.action_type == ActionTypeEnum::BuildBuilding
            && let Err(e) = self.end_action(action_id, ActionStatusEnum::Cancelled).await
        {
            tracing::error!("Failed to stop site {action_id}: {e}");
        }
    }

    /// These people have nothing to do any more, and no master.
    pub(crate) async fn free(&self, player_id: u64, unit_ids: &[u64]) {
        if let Err(e) = self.db_tables.units.free(unit_ids).await {
            tracing::error!("Failed to free {unit_ids:?}: {e}");
        }
        for &unit_id in unit_ids {
            self.bridge_sender.send(BridgeEvent::SendUnitWorkStatusUpdate {
                player_id,
                unit_id,
                working_on_action_id: None,
            });
        }
    }

    pub(crate) fn send_status(&self, info: &ActionInfo) {
        self.bridge_sender.send(BridgeEvent::SendActionStatus {
            player_id: info.player_id,
            action_id: info.action_id,
            chunk_id: info.chunk_id,
            cell: info.cell,
            status: info.status,
            action_type: info.action_type,
            completion_time: info.completion_time,
            action_name: info.name.as_ref().map(|name| {
                if info.forced { format!("{name}, sans repos") } else { name.clone() }
            }),
            unit_ids: info.unit_ids.clone(),
            field: info.field,
        });
    }

    // ---------- Learning a trade ----------

    /// The best person of the domain on the same cell who is far enough ahead.
    pub(crate) async fn find_master(
        &self,
        post: Post,
        pupil: &Worker,
        skill: &Skill,
    ) -> Result<Option<Worker>, String> {
        let mut there = self.db_tables.units.ids_on_cell(&post.cell).await?;
        there.retain(|&id| id != pupil.id);
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let people =
            load_workers(&mut db, &self.game_state.people, &there).await.map_err(failed)?;
        drop(db);
        let mut able: Vec<Worker> = people
            .into_iter()
            .filter(|one| !one.around.character.has(Trait::Distrust))
            .filter(|one| one.level(skill.id) >= pupil.level(skill.id) + settings::MASTER_LEAD)
            .collect();
        able.sort_by(|a, b| b.level(skill.id).total_cmp(&a.level(skill.id)));
        for one in able {
            if self.db_tables.units.belongs_to(one.id, post.player_id).await {
                return Ok(Some(one));
            }
        }
        Ok(None)
    }

    /// Take up the trade if it is a new one, and the master of the day.
    async fn begin_lesson(
        &self,
        player_id: u64,
        pupil: &Worker,
        trade: ProfessionEnum,
        skill: i16,
        master: Option<&Worker>,
    ) -> Result<(), String> {
        if trade != pupil.profession {
            self.db_tables.units.change_profession(pupil.id, trade).await?;
            let unit = self.db_tables.units.load_unit(pupil.id).await?;
            let face = PortraitGenerator::generate_portrait_url(
                &unit.gender,
                unit.portrait_variant_id.as_deref().unwrap_or("02m"),
                trade,
            );
            sqlx::query("UPDATE units.units SET avatar_url = $1 WHERE id = $2 AND NOT is_lord")
                .bind(&face)
                .bind(pupil.id as i64)
                .execute(&self.db_tables.pool)
                .await
                .map_err(failed)?;
            self.bridge_sender.send(BridgeEvent::SendUnitProfessionChanged {
                player_id,
                unit_id: pupil.id,
                new_profession: trade,
                new_avatar_url: (!unit.is_lord).then_some(face),
            });
        }

        // The same master goes on; another one, or none, closes the bond.
        sqlx::query(
            "UPDATE units.mentorships SET ended_at = now()
             WHERE apprentice_id = $1 AND ended_at IS NULL
               AND (skill_id <> $2 OR master_id IS DISTINCT FROM $3)",
        )
        .bind(pupil.id as i64)
        .bind(skill)
        .bind(master.map(|master| master.id as i64))
        .execute(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        if let Some(master) = master {
            sqlx::query(
                "INSERT INTO units.mentorships
                     (apprentice_id, master_id, master_name, skill_id, master_presence, master_level)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (apprentice_id) WHERE ended_at IS NULL
                 DO UPDATE SET master_level = EXCLUDED.master_level",
            )
            .bind(pupil.id as i64)
            .bind(master.id as i64)
            .bind(&master.name)
            .bind(skill)
            .bind(master.birth.presence as i16)
            .bind(master.level(skill) as f32)
            .execute(&self.db_tables.pool)
            .await
            .map_err(failed)?;
        }
        Ok(())
    }
}

/// What nature gives counts as the material; no level is needed to pick it.
pub(crate) fn gathering(found: &HarvestYield, level: f64) -> Making {
    Making { material: found.material(), ..Making::new(level, 0.0) }
}

/// The quality of an object just made, and whether it is a masterwork.
pub(crate) fn signed(quality: f64) -> (f64, bool) {
    let better = masterwork(quality, rand::random());
    (better.unwrap_or(quality), better.is_some())
}

/// How fast people work in a building, from its condition: 0 when it is closed.
pub(crate) fn ease_of(building: Option<&BuildingData>) -> f64 {
    building.map_or(1.0, |one| building_level(one.base_data.condition.into()).speed)
}

/// Of the building on the cell; ordinary where there is none.
pub(crate) fn workshop_quality(building: Option<&BuildingData>) -> f64 {
    building.map_or(settings::ORDINARY_QUALITY, |one| one.base_data.quality.into())
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
