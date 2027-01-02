//! What people do about the wild animals: fences, bringing a flock in for the night, going home
//! after an encounter. The rules are in `shared::wildlife`.

use shared::farming::Field;
use shared::protocol::messages::{ProtectMsg, Protection};
use shared::wildlife::{FENCE_WOOD, FENCE_WOOD_PER_CELL, Meeting};
use shared::{ActionStatusEnum, ActionTypeEnum, BuildingTypeEnum};

use crate::action_processor::ActionProcessor;
use crate::database::tables::{Place, Worker, hold, hold_land, load_workers, save_field, stores, take};
use crate::farming::of_another;
use crate::networking::server::bridge::BridgeEvent;
use crate::wildlife::Deed;
use crate::work::failed;

const FRENCH: i16 = 1;
const WOOD: &str = "wood";

impl ActionProcessor {
    /// The player protects a flock or a field.
    pub async fn protect(&self, player_id: u64, asked: ProtectMsg) {
        match self.try_protect(player_id, asked).await {
            Ok(fields) => self.show_fields(fields),
            Err(reason) => self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason }),
        }
    }

    async fn try_protect(&self, player_id: u64, asked: ProtectMsg) -> Result<Vec<Field>, String> {
        let ProtectMsg { cell, what } = asked;
        let lord = self.find_lord_unit_id(player_id).await?.ok_or("Aucun seigneur trouvé")?;
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        // The goods first, as everywhere.
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        hold_land(&mut tx).await.map_err(failed)?;
        if of_another(&mut tx, lord, &[cell]).await.map_err(failed)? {
            return Err("Cette terre appartient à un autre domaine".into());
        }
        let (mut fields, wood) = match what {
            Protection::FenceField => {
                let mut fields = self.whole_field(&mut tx, cell).await?;
                fields.retain(|field| !field.fenced);
                let cells = fields.len() as i32;
                (fields, cells * FENCE_WOOD_PER_CELL)
            }
            Protection::FenceFlock | Protection::Indoors(_) => {
                let change = match what {
                    Protection::Indoors(true) => "indoors = true WHERE NOT l.indoors",
                    Protection::Indoors(false) => "indoors = false WHERE l.indoors",
                    _ => "fenced = true WHERE NOT l.fenced",
                };
                let change = format!(
                    "UPDATE wildlife.livestock l SET {change} AND l.building_id = (
                         SELECT b.id FROM buildings.buildings_base b WHERE b.cell_q = $1 AND b.cell_r = $2
                             AND b.building_type_id <> $3)"
                );
                // Nothing protects the hives.
                let hives = i32::from(BuildingTypeEnum::Rucher.to_id());
                let changed = sqlx::query(&change).bind(cell.q).bind(cell.r).bind(hives).execute(&mut *tx).await;
                let changed = changed.map_err(failed)?.rows_affected() > 0;
                (vec![], if changed && what == Protection::FenceFlock { FENCE_WOOD } else { 0 })
            }
        };
        if wood > 0 && !self.dev_config.skip_resource_check() {
            let places = stores(&mut tx, lord).await.map_err(failed)?;
            let item = self.game_state.item_by_slug(WOOD).ok_or("Le bois est inconnu")?.id;
            if take(&mut tx, &places, item, wood, 0.0).await.map_err(failed)?.is_none() {
                let name = self.game_state.item_name(item, FRENCH).to_lowercase();
                return Err(format!("Il faut {wood} {name} pour cette clôture"));
            }
        }
        for field in &mut fields {
            field.fenced = true;
            save_field(&mut tx, field).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        if wood > 0 {
            self.show_stock(player_id, lord).await;
        }
        Ok(fields)
    }

    /// People met a herd: they remember it, and some go home until the morning.
    pub async fn meet(&self, deed: &Deed) {
        if let Err(e) = self.try_meet(deed).await {
            tracing::error!("An encounter: {e}");
        }
    }

    async fn try_meet(&self, deed: &Deed) -> Result<(), String> {
        let Deed::Met { species, meeting, stress, player, people, until, .. } = deed else { return Ok(()) };
        self.feel(people).await?;
        let mut db = self.db_tables.pool.begin().await.map_err(failed)?;
        let met = load_workers(&mut db, &self.game_state.people, people).await.map_err(failed)?;
        let after = |one: &Worker| {
            let mut after = one.condition;
            after.shock(*stress, &one.now(), &one.around);
            after.stress
        };
        sqlx::query(
            "UPDATE units.unit_derived_stats d SET stress = t.stress
             FROM unnest($1::bigint[], $2::float8[]) AS t (id, stress) WHERE d.unit_id = t.id",
        )
        .bind(met.iter().map(|one| one.id as i64).collect::<Vec<_>>())
        .bind(met.iter().map(after).collect::<Vec<_>>())
        .execute(&mut *db)
        .await
        .map_err(failed)?;
        db.commit().await.map_err(failed)?;
        if !meeting.stops_work() {
            return Ok(());
        }
        let stopped = self.go_home(people, *until as u64).await;
        let (Some(first), Some(name)) = (met.first(), self.game_state.get_translation("species", (*species).into(), "name", FRENCH))
        else {
            return Ok(());
        };
        let name = name.to_lowercase();
        let who = if met.len() > 1 { format!("{} et un autre", first.name) } else { first.name.clone() };
        let (goes, work) = match (met.len() > 1, stopped) {
            (true, true) => ("rentrent", " Le travail reprendra au matin."),
            (false, true) => ("rentre", " Le travail reprendra au matin."),
            (true, false) => ("rentrent", ""),
            (false, false) => ("rentre", ""),
        };
        let reason = match meeting {
            Meeting::TheyFollow => format!("{who} {goes} : des loups suivent de loin.{work}"),
            _ => format!("{who} {goes} : un animal se dresse et gronde ({name}).{work}"),
        };
        self.bridge_sender.send(BridgeEvent::SendActionError { player_id: *player, reason });
        Ok(())
    }

    /// The works of these people stop where they are, and begin again at some time. Gives whether
    /// there was one.
    pub(crate) async fn go_home(&self, people: &[u64], until: u64) -> bool {
        let mut stopped = Vec::new();
        let mut actions = self.active_actions.write().await;
        for info in actions.values_mut() {
            let concerned = info.unit_ids.iter().any(|id| people.contains(id));
            if !info.action_type.is_work() || info.action_type == ActionTypeEnum::Repair || !concerned || !info.is_active() {
                continue;
            }
            // As a round over, that gave nothing: the next one comes after the rest.
            let over = ActionStatusEnum::Completed;
            if let Err(e) = self.db_tables.actions.update_action_status(info.action_id, over).await {
                tracing::error!("Failed to stop action {}: {e}", info.action_id);
                continue;
            }
            stopped.push(info.clone());
        }
        for info in &stopped {
            actions.remove(&info.action_id);
        }
        drop(actions);
        for info in &stopped {
            if let Err(e) = self.rest_until(info.clone(), until).await {
                tracing::error!("Action {} does not wait for the morning: {e}", info.action_id);
            }
        }
        self.delay_survey(people, until).await || !stopped.is_empty()
    }
}
