//! Work: crafting, harvesting, learning a trade.
//!
//! An order repeats by itself, until another one replaces it or something is missing. Between two
//! rounds, people stay tied to the finished action: that is how the next one finds them, even
//! after the server stopped.

use std::collections::HashSet;

use shared::grid::GridCell;
use shared::people::{
    Character, Master, Skill, StressLevel, Trait, settings, work_quality, work_speed,
};
use shared::{
    ActionBaseData, ActionData, ActionSpecificTypeEnum, ActionStatusEnum, ActionTypeEnum,
    CraftResourceAction, HarvestResourceAction, HarvestYield, Manner, ProfessionEnum, Recipe,
    ResourceSpecificTypeEnum, SpecificAction, TerrainChunkId, TrainUnitAction,
    trainable_professions,
};

use crate::action_processor::{ActionInfo, ActionProcessor};
use crate::database::tables::{
    LifeEvent, Worker, consume_items, create_items, feel, load_workers, practise, remember,
};
use crate::networking::server::bridge::BridgeEvent;
use crate::units::PortraitGenerator;

/// The language of the messages.
const FRENCH: i16 = 1;
const MS_PER_HOUR: f64 = 3_600_000.0;

#[derive(Debug, Clone, Copy)]
pub enum Order {
    Craft { recipe: i32, quantity: u32 },
    Harvest(ResourceSpecificTypeEnum),
    Train(ProfessionEnum),
}

/// Where an order is carried out, and for whom.
#[derive(Debug, Clone, Copy)]
pub struct Post {
    pub player_id: u64,
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
}

/// What an order comes to, once everything is checked.
struct Plan {
    name: String,
    workers: Vec<Worker>,
    /// Real hours, before the factor of the development mode.
    hours: f64,
    action: SpecificAction,
    action_type: ActionTypeEnum,
    specific_type: ActionSpecificTypeEnum,
    /// Who learns what, and from whom.
    lesson: Option<(Worker, ProfessionEnum, i16, Option<Worker>)>,
}

/// The most skilled of them: the one whose hand is seen in the result.
fn best_at<'a>(workers: &'a [Worker], skill: &Skill) -> Option<&'a Worker> {
    workers.iter().max_by(|a, b| a.knowledge(skill).total_cmp(&b.knowledge(skill)))
}

/// What the most skilled knows.
fn best_of(workers: &[Worker], skill: &Skill) -> f64 {
    best_at(workers, skill).map_or(0.0, |worker| worker.knowledge(skill))
}

fn character_of(worker: Option<&Worker>) -> Character {
    worker.map(|worker| worker.around.character).unwrap_or_default()
}

/// How fast they go together: 1 = one craftsman of level 7.
fn speed_of(workers: &[Worker], skill: &Skill) -> f64 {
    let speed = |worker: &Worker| {
        let alone = work_speed(worker.knowledge(skill), settings::ORDINARY_QUALITY, &worker.condition);
        let teaching = if worker.teaches { settings::TEACHING_SPEED } else { 1.0 };
        let character = worker.around.character.work_speed(workers.len() > 1);
        (alone * teaching * character).max(settings::SLOWEST)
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

fn failed(error: impl std::fmt::Display) -> String {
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
                let refusal = |one: &Worker| {
                    StressLevel::of(one.condition.stress).refusal(one.around.character)
                };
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
    async fn start_work(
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
        let status = ActionStatusEnum::Pending;
        let info = self.write_round(post, &plan, unit_ids, status, forced).await?;
        self.send_status(&info);
        self.add_action(info).await;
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
        })
    }

    // ---------- Rest ----------

    /// Count what their hours, at work or not, did to these people.
    async fn feel(&self, unit_ids: &[u64]) -> Result<(), String> {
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
    async fn rest(&self, mut info: ActionInfo, workers: &[Worker]) -> Result<(), String> {
        self.set_resting(&info.unit_ids, true).await?;
        info.status = ActionStatusEnum::Resting;
        info.start_time = now();
        info.duration_ms = self.dev_config.apply_speed((rest_of(workers) * MS_PER_HOUR) as u64);
        // Rounded up, so as not to wake them just before the end.
        info.completion_time = info.start_time + info.duration_ms / 1000 + 1;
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
    async fn plan_work(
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

        let building = self.db_tables.buildings.get_building_type_at_cell(&post.cell).await?;
        {
            let actions = self.active_actions.read().await;
            let concerns = |a: &ActionInfo| a.unit_ids.iter().any(|id| unit_ids.contains(id));
            if actions.values().any(|a| !a.action_type.is_work() && concerns(a)) {
                return Err("Quelqu'un est déjà occupé".into());
            }
            // What these people leave behind makes room.
            let stays = |a: &ActionInfo| a.unit_ids.iter().any(|id| !unit_ids.contains(id));
            // An apprentice stands beside the workshop's lines, and takes none.
            let on_a_line =
                |a: &ActionInfo| a.action_type.is_work() && a.action_type != ActionTypeEnum::TrainUnit;
            let taken = actions
                .values()
                .filter(|a| a.cell == post.cell && on_a_line(a) && a.is_active())
                .filter(|a| a.unit_ids.is_empty() || stays(a))
                .count();
            if let Some(lines) = building.map(|kind| kind.production_lines() as usize)
                && !matches!(order, Order::Train(_))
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
        let workers = load_workers(&mut db, catalogue, unit_ids).await.map_err(failed)?;
        drop(db);
        let Post { player_id, chunk_id, cell } = post;

        match order {
            Order::Craft { recipe, quantity } => {
                let recipe = self.recipe(recipe)?;
                if recipe.required_building_type_id.is_some_and(|needed| {
                    building.map(|kind| kind.to_id()) != Some(needed)
                }) {
                    return Err("Ce travail demande un autre bâtiment".into());
                }
                self.check_ingredients(lord, recipe, quantity).await?;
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
                let seconds = f64::from(recipe.craft_duration_seconds) * f64::from(quantity);
                Ok(Plan {
                    name: self.game_state.item_name(recipe.result_item_id, FRENCH),
                    hours: seconds / 3600.0 / speed_of(&workers, skill),
                    action: SpecificAction::CraftResource(CraftResourceAction {
                        player_id,
                        recipe_id: recipe.id.to_string(),
                        chunk_id,
                        cell,
                        quantity,
                    }),
                    action_type: ActionTypeEnum::CraftResource,
                    specific_type: ActionSpecificTypeEnum::CraftResource,
                    lesson: None,
                    workers,
                })
            }
            Order::Harvest(resource) => {
                let yields = self.game_state.harvest_yields_for(resource.to_id());
                let first = yields.first().ok_or("Il n'y a rien à récolter ici")?;
                let skill = self.skill(first.skill_id)?;
                Ok(Plan {
                    name: self.game_state.item_name(first.result_item_id, FRENCH),
                    hours: f64::from(first.duration_seconds) / 3600.0 / speed_of(&workers, skill),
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
                    hours: settings::TRAINING_HOURS,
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
                })
            }
        }
    }

    fn recipe(&self, id: i32) -> Result<&Recipe, String> {
        self.game_state.get_recipe(id).ok_or_else(|| "Recette inconnue".into())
    }

    fn skill(&self, id: Option<i16>) -> Result<&Skill, String> {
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
    ) -> Result<(), String> {
        if self.dev_config.skip_resource_check() || recipe.ingredients.is_empty() {
            return Ok(());
        }
        let stock = self.db_tables.resources.load_inventory_summary(lord).await?;
        let missing: Vec<String> = recipe
            .ingredients
            .iter()
            .filter_map(|ingredient| {
                let needed = ingredient.quantity * quantity as i32;
                let have = stock.get(&ingredient.item_id).copied().unwrap_or(0);
                let name = self.game_state.item_name(ingredient.item_id, FRENCH);
                (have < needed).then(|| format!("{name} ({have}/{needed})"))
            })
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!("Il manque : {}", missing.join(", ")))
        }
    }

    // ---------- The end of a round ----------

    /// Everything a finished round changes, all or nothing: goods, hours, status. People stay tied
    /// to it for the next round.
    pub(crate) async fn finish_work(&self, info: &ActionInfo) -> Result<(), String> {
        let catalogue = &self.game_state.people;
        let order = self.load_order(info).await?;
        let lord = self.find_lord_unit_id(info.player_id).await?.ok_or("Aucun seigneur trouvé")?;
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        // Before the status changes: until now, they were at work.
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

        // Item, and how many more or fewer.
        let mut moved: Vec<(i32, i32)> = Vec::new();
        let mut master = None;
        let mut masterpiece = None;
        let skill = match order {
            Order::Craft { recipe, quantity } => {
                let recipe = self.recipe(recipe)?;
                let skill = self.skill(recipe.required_skill_id)?;
                let mut material = settings::ORDINARY_QUALITY;
                if !self.dev_config.skip_resource_check() && !recipe.ingredients.is_empty() {
                    let (mut sum, mut count) = (0.0, 0);
                    for ingredient in &recipe.ingredients {
                        let needed = ingredient.quantity * quantity as i32;
                        let quality = consume_items(&mut tx, lord, ingredient.item_id, needed)
                            .await
                            .map_err(failed)?
                            .ok_or_else(|| {
                                let name = self.game_state.item_name(ingredient.item_id, FRENCH);
                                format!("Il manque : {name}")
                            })?;
                        sum += quality * f64::from(needed);
                        count += needed;
                        moved.push((ingredient.item_id, -needed));
                    }
                    material = 100.0 * sum / f64::from(count);
                }
                let threshold = f64::from(recipe.required_skill_level);
                // They had the level when they began.
                let maker = best_at(&workers, skill);
                let best = best_of(&workers, skill).max(threshold);
                let quality = work_quality(best, threshold, material, character_of(maker));
                let quality = quality.unwrap_or_default();
                if let Some(maker) = maker.filter(|_| quality >= settings::EXCEPTIONAL) {
                    masterpiece = Some((maker.id, maker.name.clone(), recipe.result_item_id, quality));
                }
                let made = recipe.result_quantity * quantity as i32;
                create_items(&mut tx, lord, recipe.result_item_id, made, quality / 100.0)
                    .await
                    .map_err(failed)?;
                moved.push((recipe.result_item_id, made));
                skill
            }
            Order::Harvest(resource) => {
                let yields = self.game_state.harvest_yields_for(resource.to_id());
                let first = yields.first().ok_or("Il n'y a rien à récolter ici")?;
                let skill = self.skill(first.skill_id)?;
                let best = best_of(&workers, skill);
                let character = character_of(best_at(&workers, skill));
                for found in &yields {
                    let quality = harvest_quality(found, best, character);
                    create_items(&mut tx, lord, found.result_item_id, found.base_quantity, quality)
                        .await
                        .map_err(failed)?;
                    moved.push((found.result_item_id, found.base_quantity));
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
        // Only the first one is remembered.
        if let Some((maker, _, item, quality)) = masterpiece {
            let already: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM units.life_events
                                WHERE unit_id = $1 AND kind = 'masterpiece')",
            )
            .bind(maker as i64)
            .fetch_one(&mut *tx)
            .await
            .map_err(failed)?;
            if already {
                masterpiece = None;
            } else {
                let event = LifeEvent::Masterpiece { item, quality };
                remember(&mut tx, maker, event).await.map_err(failed)?;
            }
        }
        tx.commit().await.map_err(failed)?;

        if let Some((_, name, item, quality)) = masterpiece {
            let item = self.game_state.item_name(item, FRENCH);
            self.bridge_sender.send(BridgeEvent::SendActionError {
                player_id: info.player_id,
                reason: format!("{name} signe son premier objet d'exception : {item}, qualité {quality:.0}"),
            });
        }
        for (item_id, quantity_delta) in moved {
            let count = self.db_tables.resources.count_item_for_unit(lord, item_id).await;
            self.bridge_sender.send(BridgeEvent::SendInventoryUpdate {
                player_id: info.player_id,
                unit_id: lord,
                item_id,
                quantity_delta,
                new_total: count.unwrap_or(quantity_delta),
            });
        }
        Ok(())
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
        if let Err(reason) = self.next_round(info, post, &tied).await {
            self.free(info.player_id, &tied).await;
            self.stopped(info, &reason);
        }
    }

    async fn next_round(&self, info: &ActionInfo, post: Post, tied: &[u64]) -> Result<(), String> {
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
                actions.load_craft_data(id).await?.and_then(|(_, recipe, quantity)| {
                    let recipe = self.game_state.find_recipe(&recipe)?.id;
                    Some(Order::Craft { recipe, quantity })
                })
            }
            ActionTypeEnum::HarvestResource => {
                actions.load_harvest_data(id).await?.map(|(_, resource)| Order::Harvest(resource))
            }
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
        let unit_ids = {
            let actions = self.active_actions.read().await;
            let mine = actions
                .get(&action_id)
                .filter(|info| info.player_id == player_id && info.action_type.is_work());
            mine.map(|info| info.unit_ids.clone())
        };
        if let Some(unit_ids) = unit_ids {
            self.leave_work(&unit_ids).await;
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
        });
    }

    // ---------- Learning a trade ----------

    /// The best person of the domain on the same cell who is far enough ahead.
    async fn find_master(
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

/// What nature gives counts as the material; no level is needed to pick it. From 0 to 1.
fn harvest_quality(found: &HarvestYield, best: f64, character: Character) -> f64 {
    let material = 50.0 * f64::from(found.quality_min + found.quality_max);
    work_quality(best, 0.0, material, character).unwrap_or_default() / 100.0
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
