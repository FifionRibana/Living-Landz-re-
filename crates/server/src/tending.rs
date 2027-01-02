//! The works of the fields: a farm finds what its fields ask for, one after the other, and its
//! idle farmers see to it by themselves.

use std::collections::HashSet;

use shared::ProfessionEnum;
use shared::farming::{FARMING, Field, Plant, Task, suits_climate, task_hours};
use shared::goods::{Making, Pile};
use shared::grid::GridCell;
use shared::people::Skill;
use shared::protocol::messages::SetRotationMsg;
use shared::protocol::people::WorkOrder as Order;
use shared::BuildingData;
use sqlx::PgConnection;

use crate::action_processor::{ActionInfo, ActionProcessor};
use crate::database::tables::{
    Goods, Place, Worker, fields_at_work, fields_of, fields_to_see, hold_field, hold_land, load_workers,
    save_field, take, transfer,
};
use crate::farming::{farms, of_another};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::{Post, best_at, failed, tool_of};

const FRENCH: i16 = 1;
const MANURE: &str = "manure";
/// Crops that a rotation may hold.
const LONGEST_ROTATION: usize = 6;

/// The next thing to do for a farm.
pub(crate) struct Chore {
    pub cell: GridCell,
    pub task: Task,
    pub name: String,
    /// For someone who goes at a speed of 1.
    pub hours: f64,
}

fn verb(task: Task, plant: Plant) -> &'static str {
    match (task, plant) {
        (Task::Plough, _) => "Labour",
        (Task::Sow, Plant::Crop(_)) => "Semis",
        (Task::Sow, Plant::Orchard(_)) => "Plantation",
        (Task::Care, _) => "Entretien",
        (Task::Harvest, Plant::Crop(_)) => "Moisson",
        (Task::Harvest, Plant::Orchard(_)) => "Cueillette",
    }
}

impl ActionProcessor {
    pub(crate) fn farming_skill(&self) -> Result<&Skill, String> {
        self.skill(self.game_state.people.trade(ProfessionEnum::Farmer.to_id()).main)
    }

    fn plant_of(&self, field: &Field) -> Option<Plant<'_>> {
        self.game_state.farming.plant(field.crop?)
    }

    /// The most pressing work of the farm on this cell, where nobody else is at it: the harvest
    /// first, then what has waited the longest, then the nearest.
    pub(crate) async fn next_chore(&self, farm: GridCell, people: &[u64]) -> Result<Option<Chore>, String> {
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let fields = fields_of(&mut db, farm).await.map_err(failed)?;
        let taken = fields_at_work(&mut db, people).await.map_err(failed)?;
        drop(db);
        let taken: HashSet<GridCell> = taken.into_iter().collect();
        let far = |field: &Field| farm.to_hex().unsigned_distance_to(field.cell.to_hex());
        let due = fields.into_iter().filter(|field| !taken.contains(&field.cell)).filter_map(|mut field| {
            self.bring_up_to_date(&mut field);
            let task = field.task(self.plant_of(&field), &self.climate_of(&field))?;
            Some((task, field))
        });
        let next = due.min_by(|(task, field), (other_task, other)| {
            let waiting = other.waiting_days.total_cmp(&field.waiting_days);
            task.cmp(other_task).then(waiting).then(far(field).cmp(&far(other)))
        });
        Ok(next.and_then(|(task, field)| {
            let plant = self.plant_of(&field)?;
            let grown = self.game_state.get_translation("crop", field.crop?.into(), "name", FRENCH);
            Some(Chore {
                cell: field.cell,
                task,
                name: format!("{} : {}", verb(task, plant), grown.unwrap_or_default().to_lowercase()),
                hours: task_hours(task, plant, far(&field)),
            })
        }))
    }

    /// What a finished work changes: the field, and for a harvest the goods of its farm. Nothing
    /// when the field does not ask for it any more. Gives the field as it is now.
    pub(crate) async fn finish_chore(
        &self,
        db: &mut PgConnection,
        info: &ActionInfo,
        stores: &[Place],
        workers: &[Worker],
        farm: Option<&BuildingData>,
        workshop: f64,
    ) -> Result<Option<Field>, String> {
        let chore = self.db_tables.actions.load_farm_data(info.action_id).await?;
        let (cell, task) = chore.ok_or("Ce champ n'existe plus")?;
        let field = hold_field(db, cell).await.map_err(failed)?;
        let Some((mut field, farm)) = field.zip(farm).filter(|(field, farm)| field.farm == Some(farm.base_data.id))
        else {
            return Ok(None);
        };
        self.bring_up_to_date(&mut field);
        let Some(plant) = self.plant_of(&field) else { return Ok(None) };
        let climate = self.climate_of(&field);
        if task == Task::Harvest {
            let skill = self.farming_skill()?;
            let best = best_at(workers, skill).ok_or("Personne n'est là pour moissonner")?;
            let level = best.knowledge(skill);
            let Some(kilos) = field.reap(plant, &climate, level) else { return Ok(None) };
            let item = match plant {
                Plant::Crop(crop) => crop.item,
                Plant::Orchard(orchard) => orchard.item,
            };
            let tool = self.tool_for(Order::Tend).and_then(|kind| tool_of(best, kind));
            let making = Making { tool, workshop, ..Making::new(level, 0.0) };
            let quality = making.quality(best.around.character, rand::random()).unwrap_or_default();
            let pile = Pile::fresh(self.pieces(item, kilos), quality);
            // A farm out of the domain keeps nothing for it.
            let farm = Place::Building(farm.base_data.id);
            let to = if stores.contains(&farm) { farm } else { stores[0] };
            transfer(db, Goods::New { item, pile, made: None }, Some(to)).await.map_err(failed)?;
        } else {
            let manure = self.game_state.item_by_slug(MANURE).map(|item| item.id);
            let manured = match manure.filter(|_| task == Task::Plough && field.takes_manure()) {
                Some(item) => {
                    let dose = self.pieces(item, FARMING.manure_kilos);
                    take(db, stores, item, dose, 0.0).await.map_err(failed)?.is_some()
                }
                None => false,
            };
            if !field.work(task, plant, &climate, manured) {
                return Ok(None);
            }
        }
        save_field(db, &field).await.map_err(failed)?;
        Ok(Some(field))
    }

    /// How many of an item make so many kilos.
    fn pieces(&self, item: i32, kilos: f64) -> i32 {
        let weight = self.game_state.item(item).map_or(1.0, |item| f64::from(item.weight_kg));
        (kilos / weight.max(0.01)).round() as i32
    }

    /// The farms of a domain see to their fields, and their idle farmers go to work.
    pub(crate) async fn tend_fields(&self, domain: u64, lord: u64) {
        if let Err(e) = self.try_tend_fields(domain, lord).await {
            tracing::error!("Fields of domain {domain}: {e}");
        }
    }

    async fn try_tend_fields(&self, domain: u64, lord: u64) -> Result<(), String> {
        self.see_to_fields(domain, lord).await?;
        let Some(player_id) = self.db_tables.units.load_unit(lord).await?.player_id else {
            return Ok(());
        };
        for (id, post) in self.idle(domain, player_id, &[ProfessionEnum::Farmer.to_id()]).await? {
            if self.next_chore(post.cell, &[id]).await?.is_none() {
                continue;
            }
            self.set_to_work(post, Order::Tend, id).await?;
        }
        Ok(())
    }

    /// Someone idle begins an order that no player gave, unless they are tired.
    pub(crate) async fn set_to_work(&self, post: Post, order: Order, id: u64) -> Result<(), String> {
        self.feel(&[id]).await?;
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let worker = load_workers(&mut db, &self.game_state.people, &[id]).await.map_err(failed)?;
        drop(db);
        if worker.iter().any(|one| one.condition.needs_rest()) {
            return Ok(());
        }
        // A closed building waits for its repair.
        match self.plan_work(post, order, &[id]).await {
            Ok(plan) => self.start_work(post, plan, &[id], false).await?,
            Err(reason) => tracing::debug!("{id} stays idle: {reason}"),
        }
        Ok(())
    }

    /// Fields at rest go on with their rotation when it is time. Those whose farm is gone go to the
    /// nearest one.
    async fn see_to_fields(&self, domain: u64, lord: u64) -> Result<(), String> {
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        let cells = fields_to_see(&mut tx, domain).await.map_err(failed)?;
        if cells.is_empty() {
            return Ok(());
        }
        hold_land(&mut tx).await.map_err(failed)?;
        let farms = farms(&mut tx, lord).await.map_err(failed)?;
        let mut changed = Vec::new();
        for cell in cells {
            let Some(mut field) = hold_field(&mut tx, cell).await.map_err(failed)? else { continue };
            let before = field.clone();
            if field.is_left() {
                continue;
            }
            if field.farm.is_none() {
                let far = |(_, farm): &&(u64, GridCell)| farm.to_hex().unsigned_distance_to(cell.to_hex());
                field.farm = farms.iter().min_by_key(far).map(|(farm, _)| *farm);
            }
            self.bring_up_to_date(&mut field);
            let over = field.is_rested();
            if over {
                field.turn();
            }
            if over || field.farm != before.farm {
                save_field(&mut tx, &field).await.map_err(failed)?;
                changed.push(field);
            }
        }
        tx.commit().await.map_err(failed)?;
        self.show_fields(changed);
        Ok(())
    }

    /// The player says what a field grows next: all its cells.
    pub async fn set_rotation(&self, player_id: u64, asked: SetRotationMsg) {
        match self.try_set_rotation(player_id, asked).await {
            Ok(fields) => self.show_fields(fields),
            Err(reason) => {
                let reason = format!("La rotation ne change pas. {reason}");
                self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
            }
        }
    }

    async fn try_set_rotation(&self, player_id: u64, asked: SetRotationMsg) -> Result<Vec<Field>, String> {
        let SetRotationMsg { cell, rotation } = asked;
        let lord = self.find_lord_unit_id(player_id).await?.ok_or("Aucun seigneur trouvé")?;
        if rotation.len() > LONGEST_ROTATION {
            return Err(format!("Elle compte {LONGEST_ROTATION} cultures au plus"));
        }
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        hold_land(&mut tx).await.map_err(failed)?;
        if of_another(&mut tx, lord, &[cell]).await.map_err(failed)? {
            return Err("Cette terre appartient à un autre domaine".into());
        }
        let mut fields = self.whole_field(&mut tx, cell).await?;
        let first = &fields[0];
        if matches!(self.plant_of(first), Some(Plant::Orchard(_))) {
            return Err("Un verger reste en place".into());
        }
        if first.crop.is_none() && rotation.is_empty() {
            return Err("Un champ au repos attend une culture".into());
        }
        let mean = self.climate_of(first).mean;
        for id in rotation.iter().filter(|&&id| id != 0) {
            match self.game_state.farming.plant(*id) {
                Some(plant @ Plant::Crop(_)) if suits_climate(plant, mean).is_ok() => {}
                Some(Plant::Crop(_)) => return Err("Il fait trop froid ici pour une de ces cultures".into()),
                _ => return Err("On n'y met que des cultures".into()),
            }
        }
        for field in &mut fields {
            self.bring_up_to_date(field);
            field.rotation = rotation.clone();
            save_field(&mut tx, field).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        Ok(fields)
    }

    /// The cells of the field around a cell, from one to the next.
    pub(crate) async fn whole_field(
        &self,
        db: &mut PgConnection,
        cell: GridCell,
    ) -> Result<Vec<Field>, String> {
        let first = hold_field(db, cell).await.map_err(failed)?.filter(|field| !field.is_left());
        let first = first.ok_or("Il n'y a pas de champ ici")?;
        let (mut fields, mut seen) = (vec![first], HashSet::from([cell]));
        let mut done = 0;
        while done < fields.len() {
            for next in fields[done].cell.neighbors() {
                if seen.insert(next)
                    && let Some(field) = hold_field(db, next).await.map_err(failed)?
                    && field.is_same_field(&fields[0])
                {
                    fields.push(field);
                }
            }
            done += 1;
        }
        Ok(fields)
    }
}
