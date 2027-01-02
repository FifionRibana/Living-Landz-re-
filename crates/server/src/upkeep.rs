//! Upkeep: craftsmen repair what wears out by themselves, between two rounds of their work or
//! when they have nothing to do. The buildings wear out here too, and fall to ruin.

use std::collections::{HashMap, HashSet};

use shared::goods::{
    Making, WEAR, day_of_year, is_remade, is_winter, mean, needs_repair, repair,
};
use shared::grid::GridCell;
use shared::people::{Skill, settings};
use shared::protocol::messages::WornBuilding;
use shared::protocol::people::{LifeEvent, WorkOrder as Order};
use shared::{
    ActionSpecificTypeEnum, ActionStatusEnum, ActionTypeEnum, BuildingBaseData, BuildingData, BuildingTypeEnum,
    Recipe, RepairAction, RepairTarget, SpecificAction, TerrainChunkId, UpkeepRule, dwelling_level,
};

use crate::action_processor::{ActionInfo, ActionProcessor};
use crate::database::tables::{
    BuildingsTable, Life, Made, Outside, Part, Place, Worker, Worn, feel, hold, load_workers, mend,
    practise, remake, remember, wear_out, worn_object, worn_objects,
};
use crate::networking::server::bridge::BridgeEvent;
use crate::population::take_parts;
use crate::work::{
    Plan, Post, best_at, ease_of, failed, signed, speed_of, tool_of, workshop_quality,
};

const FRENCH: i16 = 1;
/// The skills that maintain a building: either will do.
const BUILDERS: [&str; 2] = ["carpentry", "masonry"];
/// A workshop where nobody worked for so many days is empty.
const IDLE_DAYS: f64 = 7.0;

/// The domain that a player leads.
struct Domain {
    id: i64,
    lord: u64,
    rule: UpkeepRule,
}

/// Something to repair, and what it takes.
struct Job<'a> {
    target: RepairTarget,
    name: String,
    skill: &'a Skill,
    /// For a craftsman who goes at a speed of 1.
    seconds: f64,
}

/// What becomes of an object in the hands of a craftsman.
struct Mending {
    /// The best condition after a repair, or nothing when it is made again.
    condition: Option<f64>,
    seconds: f64,
    materials: Vec<(i32, f64)>,
}

fn mending(object: &Worn, recipe: &Recipe, level: f64) -> Option<Mending> {
    let (condition, max) = (object.condition.into(), object.condition_max.into());
    let threshold = f64::from(recipe.required_skill_level);
    let count = f64::from(recipe.result_quantity.max(1));
    let (condition, time, material) = if is_remade(max, level, threshold) {
        (None, 1.0, 1.0 - WEAR.repair.scrap_share)
    } else {
        let done = repair(condition, max, level, threshold)?;
        (Some(done.condition), done.time, done.material)
    };
    let part = |quantity: i32| f64::from(quantity) / count * material;
    Some(Mending {
        condition,
        seconds: f64::from(recipe.craft_duration_seconds) / count * time,
        materials: recipe.ingredients.iter().map(|one| (one.item_id, part(one.quantity))).collect(),
    })
}

/// Buildings where people live or work, by the number of the building.
fn lived_in(all: &[(&BuildingData, &Life)], is_workshop: impl Fn(BuildingTypeEnum) -> bool) -> HashSet<i64> {
    // The people of a domain fill its homes, the oldest first.
    let mut to_house: HashMap<i64, i32> = HashMap::new();
    let used = |(building, life): &&(&BuildingData, &Life)| {
        let Some(kind) = building.to_building_type() else { return true };
        let is_home = kind == BuildingTypeEnum::Campement || dwelling_level(kind.to_id()).is_some();
        if is_home {
            let Some(domain) = life.domain else { return life.someone };
            let left = to_house.entry(domain).or_insert(life.population);
            let filled = *left > 0;
            *left -= kind.housing_capacity() as i32;
            filled || life.someone
        } else if is_workshop(kind) {
            life.days_idle < IDLE_DAYS
        } else {
            life.population > 0 || life.someone
        }
    };
    all.iter().filter(used).map(|(_, life)| life.id).collect()
}

impl ActionProcessor {
    async fn domain_of(&self, player_id: u64) -> Result<Option<Domain>, String> {
        let led: Option<(i64, i64, f32, f32)> = sqlx::query_as(
            "SELECT o.id, l.id, o.repair_below, o.upkeep_below FROM organizations.organizations o
             JOIN units.units l ON l.id = o.leader_unit_id
             WHERE l.player_id = $1 AND l.is_lord AND o.organization_type_id BETWEEN 1 AND 19
             ORDER BY o.id LIMIT 1",
        )
        .bind(player_id as i64)
        .fetch_optional(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        Ok(led.map(|(id, lord, objects, buildings)| Domain {
            id,
            lord: lord as u64,
            rule: UpkeepRule { objects, buildings },
        }))
    }

    /// The player says when things are repaired.
    pub async fn set_upkeep(&self, player_id: u64, rule: UpkeepRule) {
        let sound = |below: f32| if below.is_finite() { below.clamp(0.0, 100.0) } else { 0.0 };
        let written = sqlx::query(
            "UPDATE organizations.organizations SET repair_below = $2, upkeep_below = $3
             WHERE organization_type_id BETWEEN 1 AND 19 AND leader_unit_id IN (
                 SELECT id FROM units.units WHERE player_id = $1 AND is_lord)",
        )
        .bind(player_id as i64)
        .bind(sound(rule.objects))
        .bind(sound(rule.buildings))
        .execute(&self.db_tables.pool)
        .await;
        if let Err(e) = written {
            let reason = failed(e);
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
        // Another rule, other buildings to see to.
        self.show_worn(player_id, None).await;
    }

    /// Tells a player the buildings of their domain that need care. With a lord, only if it is
    /// theirs.
    pub(crate) async fn show_worn(&self, player_id: u64, lord: Option<u64>) {
        let read = async {
            let Some(domain) = self.domain_of(player_id).await? else { return Ok(None) };
            if lord.is_some_and(|lord| lord != domain.lord) {
                return Ok(None);
            }
            let below = WEAR.buildings.levels[0].from.max(domain.rule.buildings.into());
            let all = self.db_tables.buildings.worn(domain.id, below).await.map_err(failed)?;
            let short = |building: BuildingData| {
                let BuildingBaseData { cell, building_type_id, condition, .. } = building.base_data;
                WornBuilding { cell, building_type_id, condition }
            };
            Ok::<_, String>(Some(all.into_iter().map(short).collect()))
        };
        match read.await {
            Ok(Some(buildings)) => {
                self.bridge_sender.send(BridgeEvent::SendWornBuildings { player_id, buildings })
            }
            Ok(None) => {}
            Err(e) => tracing::error!("Worn buildings of player {player_id} not sent: {e}"),
        }
    }

    // ---------- Finding something to repair ----------

    /// Between two rounds of an order. True when a repair begins: the order goes on after it.
    pub(crate) async fn repair_between(
        &self,
        action_id: u64,
        order: Order,
        post: Post,
        people: &[u64],
    ) -> Result<bool, String> {
        let skill = match order {
            Order::Craft { recipe, .. } => self.recipe(recipe)?.required_skill_id,
            Order::Harvest(_) | Order::Tend => None,
            // A pupil is no craftsman yet.
            Order::Train(_) | Order::Guard => return Ok(false),
        };
        self.repair_something(post, people, skill, Some(action_id)).await
    }

    /// The craftsmen of a domain who have nothing to do repair what needs it.
    pub(crate) async fn look_after(&self, domain: u64, lord: u64) {
        if let Err(e) = self.try_look_after(domain, lord).await {
            tracing::error!("Upkeep of domain {domain}: {e}");
        }
    }

    async fn try_look_after(&self, domain: u64, lord: u64) -> Result<(), String> {
        let Some(player_id) = self.db_tables.units.load_unit(lord).await?.player_id else {
            return Ok(());
        };
        let crafts: HashSet<i16> = self.mending_skills().collect();
        let trades = &self.game_state.people.trades;
        let trades: Vec<i16> = trades
            .iter()
            .filter(|(_, trade)| trade.main.is_some_and(|main| crafts.contains(&main)))
            .map(|(&id, _)| id)
            .collect();
        for (id, post) in self.idle(domain, player_id, &trades).await? {
            self.feel(&[id]).await?;
            self.repair_something(post, &[id], None, None).await?;
        }
        Ok(())
    }

    /// The people of a domain with one of these trades who have nothing to do, and where they are.
    pub(crate) async fn idle(
        &self,
        domain: u64,
        player_id: u64,
        trades: &[i16],
    ) -> Result<Vec<(u64, Post)>, String> {
        let idle: Vec<(i64, i32, i32, i32, i32)> = sqlx::query_as(
            "SELECT u.id, u.current_chunk_x, u.current_chunk_y, u.current_cell_q, u.current_cell_r
             FROM organizations.members m JOIN units.units u ON u.id = m.unit_id
             WHERE m.organization_id = $1 AND NOT u.is_lord AND u.working_on_action_id IS NULL
               AND u.current_cell_q IS NOT NULL AND u.profession_id = ANY($2)
               AND NOT EXISTS (SELECT FROM combat.fighters f WHERE f.unit_id = u.id AND f.outcome IS NULL)
               AND NOT EXISTS (SELECT FROM organizations.survey_members s WHERE s.unit_id = u.id)
               AND NOT EXISTS (SELECT FROM combat.wounds w
                   WHERE w.unit_id = u.id AND w.severity = 'severe' AND w.heals_at > now())
             ORDER BY u.id",
        )
        .bind(domain as i64)
        .bind(trades)
        .fetch_all(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        // Those on their way are not tied to their move.
        let busy: HashSet<u64> = {
            let actions = self.active_actions.read().await;
            actions.values().flat_map(|a| a.unit_ids.iter().copied()).collect()
        };
        let idle = idle.into_iter().filter(|one| !busy.contains(&(one.0 as u64)));
        let at = |(id, x, y, q, r)| {
            let (chunk_id, cell) = (TerrainChunkId { x, y }, GridCell { q, r });
            (id as u64, Post { player_id, chunk_id, cell })
        };
        Ok(idle.map(at).collect())
    }

    /// The skills that repair something.
    fn mending_skills(&self) -> impl Iterator<Item = i16> {
        let game = &self.game_state;
        let wears = |recipe: &&Recipe| game.item(recipe.result_item_id).is_some_and(|item| item.wears);
        let crafts = game.recipes.iter().filter(wears).filter_map(|recipe| recipe.required_skill_id);
        crafts.chain(BUILDERS.iter().filter_map(|slug| Some(game.people.by_slug(slug)?.id)))
    }

    /// `ordered`: the skill of the work they are at, besides the one of their trade.
    async fn repair_something(
        &self,
        post: Post,
        people: &[u64],
        ordered: Option<i16>,
        then: Option<u64>,
    ) -> Result<bool, String> {
        let Some(domain) = self.domain_of(post.player_id).await? else { return Ok(false) };
        let catalogue = &self.game_state.people;
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let mut workers = load_workers(&mut db, catalogue, people).await.map_err(failed)?;
        drop(db);
        if workers.iter().any(|one| one.condition.needs_rest()) {
            return Ok(false);
        }
        let standing = self.db_tables.buildings.load_on(&post.cell).await?;
        let Some(job) = self.find_job(&domain, standing.as_ref(), &workers, ordered).await? else {
            return Ok(false);
        };
        if let Some(kind) = self.tool_of_craft(job.skill) {
            self.choose_tools(domain.lord, kind, job.skill, &mut workers).await?;
        }
        // An object is repaired in the workshop, a building where it stands.
        let ease = match job.target {
            RepairTarget::Object(_) => ease_of(standing.as_ref()) * self.ease_of_way(standing.as_ref()).await?,
            RepairTarget::Building(_) => 1.0,
        };
        let plan = Plan {
            name: format!("Réparer : {}", job.name),
            hours: job.seconds / 3600.0 / speed_of(&workers, job.skill) / ease,
            action: SpecificAction::Repair(RepairAction { target: job.target, then }),
            action_type: ActionTypeEnum::Repair,
            specific_type: ActionSpecificTypeEnum::Repair,
            lesson: None,
            workers,
            lord: domain.lord,
        };
        self.start_work(post, plan, people, false).await?;
        if matches!(job.target, RepairTarget::Building(_)) {
            // Someone sees to it: no need to tell any more.
            self.show_worn(post.player_id, None).await;
        }
        Ok(true)
    }

    /// The most worn first, objects then buildings: what these people can repair here, with what
    /// the domain has.
    async fn find_job(
        &self,
        domain: &Domain,
        standing: Option<&BuildingData>,
        workers: &[Worker],
        ordered: Option<i16>,
    ) -> Result<Option<Job<'_>>, String> {
        let catalogue = &self.game_state.people;
        // The best of those whose craft it is.
        let level_in = |skill: &Skill| {
            let craft = |one: &&Worker| {
                ordered == Some(skill.id)
                    || catalogue.trade(one.profession.to_id()).main == Some(skill.id)
            };
            let levels = workers.iter().filter(craft).map(|one| one.knowledge(skill));
            levels.max_by(f64::total_cmp)
        };
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let open = standing.filter(|one| ease_of(Some(one)) > 0.0).and_then(BuildingData::in_use);
        let below = f64::from(domain.rule.objects);
        for object in worn_objects(&mut db, domain.lord, below).await.map_err(failed)? {
            if !needs_repair(object.condition.into(), object.condition_max.into(), below) {
                continue;
            }
            let Some(recipe) = self.recipe_of(object.item_id) else { continue };
            let needed = recipe.required_building_type_id;
            if needed.is_some() && needed != open.map(|kind| kind.to_id()) {
                continue;
            }
            let skill = self.skill(recipe.required_skill_id)?;
            let Some(mending) = level_in(skill).and_then(|level| mending(&object, recipe, level)) else {
                continue;
            };
            if self.has_parts(&mut db, domain, &mending.materials).await? {
                return Ok(Some(Job {
                    target: RepairTarget::Object(object.id as u64),
                    name: self.game_state.item_name(object.item_id, FRENCH),
                    skill,
                    seconds: mending.seconds,
                }));
            }
        }
        let skills = BUILDERS.iter().filter_map(|slug| catalogue.by_slug(slug));
        let best = skills
            .filter_map(|skill| Some((skill, level_in(skill)?)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((skill, _)) = best else { return Ok(None) };
        let below = f64::from(domain.rule.buildings);
        for building in self.db_tables.buildings.worn(domain.id, below).await.map_err(failed)? {
            let (seconds, materials) = self.building_repair(&building);
            if self.has_parts(&mut db, domain, &materials).await? {
                let kind = i32::from(building.base_data.building_type_id);
                return Ok(Some(Job {
                    target: RepairTarget::Building(building.base_data.id),
                    name: self.game_state.building_type_name(kind, FRENCH),
                    skill,
                    seconds,
                }));
            }
        }
        Ok(None)
    }

    fn recipe_of(&self, item: i32) -> Option<&Recipe> {
        self.game_state.recipes.iter().find(|recipe| recipe.result_item_id == item)
    }

    /// The time and the materials that bring a building back to its best, with all its sizes.
    fn building_repair(&self, building: &BuildingData) -> (f64, Vec<(i32, f64)>) {
        let base = &building.base_data;
        let (rule, kind) = (&WEAR.buildings, i32::from(base.building_type_id));
        let missing = f64::from(building.size().max(1)) * (1.0 - f64::from(base.condition) / 100.0);
        let costs = self.game_state.building_costs(kind).iter();
        let part = |quantity: i32| f64::from(quantity) * rule.repair_material_share * missing;
        let new = f64::from(self.game_state.building_duration_seconds(kind));
        let materials = costs.map(|cost| (cost.item_id, part(cost.quantity))).collect();
        (new * rule.repair_time_share * missing, materials)
    }

    async fn has_parts(
        &self,
        db: &mut sqlx::PgConnection,
        domain: &Domain,
        materials: &[(i32, f64)],
    ) -> Result<bool, String> {
        if self.dev_config.skip_resource_check() {
            return Ok(true);
        }
        let there = take_parts(db, domain.id, domain.lord, materials, false).await;
        Ok(there.map_err(failed)?.is_some())
    }

    // ---------- The end of a repair ----------

    /// Everything a repair changes, all or nothing. When the thing is gone or materials are
    /// missing after all, nothing is repaired and the people go on.
    pub(crate) async fn finish_repair(&self, info: &ActionInfo) -> Result<(), String> {
        let catalogue = &self.game_state.people;
        let domain = self.domain_of(info.player_id).await?.ok_or("Ce domaine n'existe plus")?;
        let standing = self.db_tables.buildings.load_on(&info.cell).await?;
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        hold(&mut tx, &[Place::Person(domain.lord)]).await.map_err(failed)?;
        feel(&mut tx, &info.unit_ids, self.dev_config.speed_factor()).await.map_err(failed)?;
        let (hours, object, building): (f64, Option<i64>, Option<i64>) = sqlx::query_as(
            "UPDATE actions.scheduled_actions a SET status_id = $2 FROM actions.repair_actions r
             WHERE a.id = $1 AND r.action_id = a.id
             RETURNING a.work_hours, r.item_instance_id, r.building_id",
        )
        .bind(info.action_id as i64)
        .bind(ActionStatusEnum::Completed.to_id())
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
        let mut workers = load_workers(&mut tx, catalogue, &info.unit_ids).await.map_err(failed)?;

        let (mut skill, mut masterpiece, mut repaired) = (None, None, None);
        if let Some(id) = object
            && let Some(object) =
                worn_object(&mut tx, domain.lord, id as u64).await.map_err(failed)?
            && let Some(recipe) = self.recipe_of(object.item_id)
        {
            let craft = self.skill(recipe.required_skill_id)?;
            let maker = best_at(&workers, craft).ok_or("Personne n'est resté au travail")?;
            if let Some(mending) = mending(&object, recipe, maker.knowledge(craft))
                && let Some(parts) = self.take(&mut tx, &domain, &mending.materials).await?
            {
                match mending.condition {
                    Some(condition) => mend(&mut tx, id, condition).await.map_err(failed)?,
                    None => {
                        let kind = self.tool_of_craft(craft);
                        let making = Making {
                            material: match parts.as_slice() {
                                [] => settings::ORDINARY_QUALITY,
                                parts => mean(parts.iter().map(|&(_, n, quality)| (n.max(1), quality))),
                            },
                            tool: kind.and_then(|kind| tool_of(maker, kind)),
                            workshop: workshop_quality(standing.as_ref()),
                            ..Making::new(
                                maker.knowledge(craft),
                                recipe.required_skill_level.into(),
                            )
                        };
                        let quality = making.quality(maker.around.character, rand::random());
                        let (quality, masterwork) = signed(quality.unwrap_or_default());
                        let part = |&(item, _, quality): &(i32, i32, f64)| Part { item, quality };
                        let made = Made {
                            maker: (maker.id, maker.name.clone()),
                            parts: parts.iter().map(part).collect(),
                            masterwork,
                        };
                        remake(&mut tx, id, quality, &made).await.map_err(failed)?;
                        if masterwork {
                            let event = LifeEvent::Masterpiece { item: object.item_id, quality };
                            remember(&mut tx, maker.id, event).await.map_err(failed)?;
                            masterpiece = Some((made.maker.1, object.item_id, quality));
                        }
                    }
                }
                skill = Some(craft);
            }
        } else if let Some(id) = building {
            // Read again: it wore out a little more meanwhile.
            let worn = self.db_tables.buildings.worn_one(&mut tx, id as u64).await.map_err(failed)?;
            if let Some(worn) = worn {
                let (_, materials) = self.building_repair(&worn);
                if self.take(&mut tx, &domain, &materials).await?.is_some() {
                    BuildingsTable::restore(&mut tx, id as u64).await.map_err(failed)?;
                    let level = |skill: &Skill| best_at(&workers, skill).map(|one| one.knowledge(skill));
                    let skills = BUILDERS.iter().filter_map(|slug| catalogue.by_slug(slug));
                    skill = skills.max_by(|a, b| level(a).partial_cmp(&level(b)).unwrap());
                    repaired = Some(worn);
                }
            }
        }
        if let Some(skill) = skill {
            for worker in &mut workers {
                practise(&mut tx, catalogue, worker, skill, hours, None).await.map_err(failed)?;
            }
            let kind = self.tool_of_craft(skill);
            let tools = workers.iter().filter_map(|one| one.tool);
            let used: Vec<(u64, f64)> = tools
                .filter(|tool| Some(tool.item) == kind && Some(tool.id as i64) != object)
                .map(|tool| (tool.id, hours))
                .collect();
            wear_out(&mut tx, &used).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;

        if let Some((name, item, quality)) = masterpiece {
            self.tell_masterpiece(info.player_id, &name, item, quality);
        }
        self.show_stock(info.player_id, domain.lord).await;
        if let Some(building) = repaired {
            self.show_finished(building.base_data.cell).await;
            self.show_worn(info.player_id, None).await;
            if building.base_data.condition < 1.0 {
                self.send_population_update(info.player_id).await;
            }
        }
        Ok(())
    }

    async fn take(
        &self,
        db: &mut sqlx::PgConnection,
        domain: &Domain,
        materials: &[(i32, f64)],
    ) -> Result<Option<Vec<(i32, i32, f64)>>, String> {
        if self.dev_config.skip_resource_check() {
            return Ok(Some(vec![]));
        }
        take_parts(db, domain.id, domain.lord, materials, true).await.map_err(failed)
    }

    /// Back to the work a repair came before, or on to the next repair.
    pub(crate) async fn after_repair(
        &self,
        info: &ActionInfo,
        post: Post,
        tied: &[u64],
    ) -> Result<(), String> {
        let then: Option<(i64, i16, bool)> = sqlx::query_as(
            "SELECT a.id, a.action_type_id, a.forced FROM actions.repair_actions r
             JOIN actions.scheduled_actions a ON a.id = r.then_action_id WHERE r.action_id = $1",
        )
        .bind(info.action_id as i64)
        .fetch_optional(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        if let Some((id, kind, forced)) = then
            && let Some(action_type) = ActionTypeEnum::from_id(kind)
        {
            self.db_tables.units.set_units_working_on(tied, id as u64).await?;
            let info = ActionInfo { action_id: id as u64, action_type, forced, name: None, field: None, ..info.clone() };
            return self.next_round(&info, post, tied, false).await;
        }
        if !self.repair_something(post, tied, None, None).await? {
            self.free(info.player_id, tied).await;
        }
        Ok(())
    }

    // ---------- The wear of the buildings ----------

    /// The hours gone by since the last pass wear out all the buildings.
    pub(crate) async fn wear_buildings(&self) {
        let game = &self.game_state;
        let workshops: HashSet<i16> =
            game.recipes.iter().filter_map(|recipe| recipe.required_building_type_id).collect();
        let (today, layout) = (day_of_year(), &self.grid_config.layout);
        let outside = |all: &[(&BuildingData, &Life)]| -> Vec<Outside> {
            let lived_in = lived_in(all, |kind| workshops.contains(&kind.to_id()));
            let of = |(building, life): &(&BuildingData, &Life)| {
                let center = layout.hex_to_world_pos(building.base_data.cell.to_hex());
                let mean = self.world.mean_at(center);
                Outside { lived_in: lived_in.contains(&life.id), winter: is_winter(mean, today) }
            };
            all.iter().map(of).collect()
        };
        let speed = self.dev_config.speed_factor() as f64;
        let changed = match self.db_tables.buildings.wear_out(speed, outside).await {
            Ok(changed) => changed,
            Err(e) => return tracing::error!("The buildings did not wear out: {e}"),
        };
        // Whether one of its buildings has just closed: fewer beds.
        let mut domains: HashMap<i64, bool> = HashMap::new();
        for one in &changed {
            if let Some(domain) = one.domain {
                *domains.entry(domain).or_default() |= one.closed;
            }
        }
        for one in changed {
            self.show_finished(one.cell).await;
        }
        for (domain, closed) in domains {
            let player: Result<Option<i64>, _> = sqlx::query_scalar(
                "SELECT l.player_id FROM organizations.organizations o
                 JOIN units.units l ON l.id = o.leader_unit_id
                 WHERE o.id = $1 AND l.player_id IS NOT NULL",
            )
            .bind(domain)
            .fetch_optional(&self.db_tables.pool)
            .await;
            if let Ok(Some(player)) = player {
                self.show_worn(player as u64, None).await;
                if closed {
                    self.show_domain(player as u64).await;
                    self.send_population_update(player as u64).await;
                }
            }
        }
    }

    /// Everyone sees the state of a building, a dwelling too.
    async fn show_finished(&self, cell: GridCell) {
        match self.db_tables.buildings.load_on(&cell).await {
            Ok(building) => self.bridge_sender.send(BridgeEvent::BroadcastBuilding { cell, building }),
            Err(e) => tracing::error!("Building on ({},{}) not sent: {e}", cell.q, cell.r),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(level: i32) -> Recipe {
        let mut recipe = Recipe::default();
        recipe.required_skill_level = level;
        recipe.craft_duration_seconds = 1200;
        recipe.result_quantity = 1;
        recipe
    }

    #[test]
    fn a_worn_object_is_repaired_then_made_again() {
        let object = |condition, condition_max| Worn { id: 1, item_id: 1, condition, condition_max };
        let done = mending(&object(50.0, 100.0), &recipe(5), 5.0).unwrap();
        assert_eq!((done.condition, done.seconds), (Some(92.0), 150.0));
        let done = mending(&object(40.0, 58.0), &recipe(5), 5.0).unwrap();
        assert_eq!((done.condition, done.seconds), (None, 1200.0));
        // Able to repair, not to make a new one.
        assert!(mending(&object(40.0, 58.0), &recipe(5), 3.0).unwrap().condition.is_some());
        assert!(mending(&object(40.0, 58.0), &recipe(5), 1.0).is_none());
    }
}
