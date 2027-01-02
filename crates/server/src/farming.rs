//! What players do with the fields. The rules are in `shared::farming`.

use std::collections::HashSet;

use shared::farming::{
    Climate, Field, FieldState, MAX_PAINTED, Refusal, row_angles, starting_fertility, survey,
};
use shared::grid::GridCell;
use shared::protocol::messages::PaintFieldsMsg;
use shared::{BuildingTypeEnum, territory};
use sqlx::PgConnection;

use crate::action_processor::ActionProcessor;
use crate::database::tables::{hold_field, hold_land, save_field};
use crate::networking::server::bridge::BridgeEvent;

fn failed(e: sqlx::Error) -> String {
    format!("Erreur DB: {e}")
}

fn why(refusal: Refusal, place: impl Fn(territory::Refusal) -> String) -> String {
    match refusal {
        Refusal::Place(why) => place(why),
        Refusal::Barren => "Rien ne pousse sur une de ces cases".into(),
        Refusal::TooCold => "Il fait trop froid ici pour cette plante".into(),
        Refusal::TooHot => "Il fait trop chaud ici pour cette plante".into(),
        Refusal::NoFarm => "Il faut d'abord une ferme".into(),
    }
}

impl ActionProcessor {
    /// Plants what a player painted, or gives it back to the grass: all the cells, or none.
    pub async fn paint_fields(&self, player_id: u64, asked: PaintFieldsMsg) {
        match self.paint(player_id, asked).await {
            Ok(fields) => self.show_fields(fields),
            Err(reason) => {
                let reason = format!("Les champs ne sont pas tracés. {reason}");
                self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
            }
        }
    }

    pub(crate) fn show_fields(&self, fields: Vec<Field>) {
        if !fields.is_empty() {
            self.bridge_sender.send(BridgeEvent::BroadcastFields { fields });
        }
    }

    async fn paint(&self, player_id: u64, asked: PaintFieldsMsg) -> Result<Vec<Field>, String> {
        let PaintFieldsMsg { plant, cells } = asked;
        let lord = self.find_lord_unit_id(player_id).await?.ok_or("Aucun seigneur trouvé")?;
        if cells.len() > MAX_PAINTED {
            return Err(format!("Un geste couvre {MAX_PAINTED} cases au plus"));
        }
        let mut seen = HashSet::new();
        let mut cells: Vec<_> = cells.into_iter().filter(|cell| seen.insert(*cell)).collect();
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        // Nobody builds there meanwhile.
        hold_land(&mut tx).await.map_err(failed)?;
        if of_another(&mut tx, lord, &cells).await.map_err(failed)? {
            return Err("Cette terre appartient à un autre domaine".into());
        }
        let mut changed = Vec::new();
        let Some(id) = plant else {
            for cell in cells {
                if let Some(mut field) = hold_field(&mut tx, cell).await.map_err(failed)?
                    && !field.is_left()
                {
                    self.bring_up_to_date(&mut field);
                    field.leave();
                    save_field(&mut tx, &field).await.map_err(failed)?;
                    changed.push(field);
                }
            }
            tx.commit().await.map_err(failed)?;
            return Ok(changed);
        };

        let plant = self.game_state.farming.plant(id).ok_or("Cette plante est inconnue")?;
        let around = self.look_around(&mut tx, lord, &cells).await?;
        // Painted again with the same plant, a field goes on as it is.
        cells.retain(|cell| around.fields.get(cell).is_none_or(|field| field.crop != Some(id)));
        let farms = farms(&mut tx, lord).await.map_err(failed)?;
        let places: Vec<_> = farms.iter().map(|(_, cell)| *cell).collect();
        let mean = |cell: &GridCell| around.means.get(&around.cells.get(cell)?.chunk).copied();
        let found = survey(&cells, plant, &places, |cell| around.land(cell), mean);
        if let Some((cell, refusal)) = cells.iter().zip(found).find_map(|(cell, found)| Some((cell, found.err()?))) {
            return Err(why(refusal, |why| around.phrase(cell, why)));
        }
        let beside = |cell: &GridCell| {
            around.fields.get(cell).filter(|field| field.crop == Some(id)).map(|field| field.row_angle)
        };
        let angles = row_angles(&cells, beside, &around.streets, &self.grid_config.layout);
        for cell in &cells {
            let land = &around.cells[cell];
            let far = |(_, farm): &&(u64, GridCell)| farm.to_hex().unsigned_distance_to(cell.to_hex());
            let known = hold_field(&mut tx, *cell).await.map_err(failed)?;
            let mut field = known.unwrap_or(Field {
                cell: *cell,
                chunk: cell.to_chunk_id(&self.grid_config.layout),
                crop: None,
                farm: None,
                row_angle: 0,
                state: FieldState::Marked,
                growth: 0.0,
                care: 0.0,
                fertility: starting_fertility(land.biome).unwrap_or_default(),
                waiting_days: 0.0,
                age_days: 0.0,
                eaten: 0.0,
                fenced: false,
                rotation: vec![],
                computed_at: now(),
            });
            self.bring_up_to_date(&mut field);
            field.start_again();
            field.crop = Some(id);
            field.farm = farms.iter().min_by_key(far).map(|(farm, _)| *farm);
            field.row_angle = angles[cell];
            save_field(&mut tx, &field).await.map_err(failed)?;
            changed.push(field);
        }
        tx.commit().await.map_err(failed)?;
        tracing::info!("Player {player_id} painted {} fields of plant {id}", changed.len());
        Ok(changed)
    }

    pub(crate) fn climate_of(&self, field: &Field) -> Climate {
        Climate::now(self.world.chunk_mean(&field.chunk), self.dev_config.speed_factor() as f64)
    }

    /// Lets the time gone by since a field was last computed act on it.
    pub(crate) fn bring_up_to_date(&self, field: &mut Field) {
        let climate = self.climate_of(field);
        let plant = field.crop.and_then(|id| self.game_state.farming.plant(id));
        let now = now();
        field.pass(plant, &climate, ((now - field.computed_at) / 86_400.0).max(0.0));
        field.computed_at = now;
    }

    /// The fields of a domain that ends go back to the grass.
    pub async fn leave_fields(&self, domain: u64) {
        let leave = async {
            let mut tx = self.db_tables.pool.begin().await?;
            hold_land(&mut tx).await?;
            let cells: Vec<(i32, i32)> = sqlx::query_as(
                "SELECT f.cell_q, f.cell_r FROM farming.fields f
                 LEFT JOIN buildings.buildings_base b ON b.id = f.farm_id
                 WHERE EXISTS (SELECT 1 FROM organizations.territory_cells t WHERE t.organization_id = $1
                     AND ((t.cell_q, t.cell_r) = (f.cell_q, f.cell_r) OR (t.cell_q, t.cell_r) = (b.cell_q, b.cell_r)))",
            )
            .bind(domain as i64)
            .fetch_all(&mut *tx)
            .await?;
            let mut left = Vec::new();
            for (q, r) in cells {
                if let Some(mut field) = hold_field(&mut tx, GridCell { q, r }).await?
                    && !field.is_left()
                {
                    self.bring_up_to_date(&mut field);
                    field.leave();
                    save_field(&mut tx, &field).await?;
                    left.push(field);
                }
            }
            tx.commit().await?;
            Ok::<_, sqlx::Error>(left)
        };
        match leave.await {
            Ok(left) => self.show_fields(left),
            Err(e) => tracing::error!("The fields of domain {domain} were not left: {e}"),
        }
    }
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
}

/// Whether some of these cells are the land of someone else, or worked by their farms.
pub(crate) async fn of_another(db: &mut PgConnection, lord: u64, cells: &[GridCell]) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "WITH painted AS (SELECT * FROM unnest($1::int[], $2::int[]) AS c (q, r)),
              held AS (SELECT q, r FROM painted
                  UNION SELECT b.cell_q, b.cell_r FROM painted
                  JOIN farming.fields f ON f.cell_q = q AND f.cell_r = r
                  JOIN buildings.buildings_base b ON b.id = f.farm_id)
         SELECT EXISTS (SELECT 1 FROM held
             JOIN organizations.territory_cells t ON t.cell_q = q AND t.cell_r = r
             JOIN organizations.organizations o ON o.id = t.organization_id
             WHERE o.leader_unit_id IS DISTINCT FROM $3)",
    )
    .bind(cells.iter().map(|cell| cell.q).collect::<Vec<_>>())
    .bind(cells.iter().map(|cell| cell.r).collect::<Vec<_>>())
    .bind(lord as i64)
    .fetch_one(db)
    .await
}

/// The finished farms that belong to no other lord.
pub(crate) async fn farms(db: &mut PgConnection, lord: u64) -> Result<Vec<(u64, GridCell)>, sqlx::Error> {
    let farms: Vec<(i64, i32, i32)> = sqlx::query_as(
        "SELECT b.id, b.cell_q, b.cell_r FROM buildings.buildings_base b
         WHERE b.building_type_id = $1 AND b.is_built AND NOT EXISTS (
             SELECT 1 FROM organizations.territory_cells t
             JOIN organizations.organizations o ON o.id = t.organization_id
             WHERE t.cell_q = b.cell_q AND t.cell_r = b.cell_r AND o.leader_unit_id IS DISTINCT FROM $2)
         ORDER BY b.id",
    )
    .bind(i32::from(BuildingTypeEnum::Ferme.to_id()))
    .bind(lord as i64)
    .fetch_all(db)
    .await?;
    Ok(farms.into_iter().map(|(id, q, r)| (id as u64, GridCell { q, r })).collect())
}
