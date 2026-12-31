use std::collections::HashMap;

use bevy::prelude::*;

use shared::goods::{ruin, weather};
use shared::kit::{Roof, Wall};
use shared::land::Place;
use shared::people::settings::CATCH_UP_DAYS;
use shared::{
    ActionTypeEnum, BuildingBaseData, BuildingCategoryEnum, BuildingData, BuildingTypeEnum, TerrainChunkId, Tier,
    grid::GridCell,
};
use sqlx::postgres::PgRow;
use sqlx::{Connection, FromRow, PgConnection, PgPool, Row};

use super::{IS_FIELD, clear_out, hold_land, is_field};
use crate::world::placement::is_near;

/// A building and its place, before its sizes.
/// `worked`: a work is under way there, see `ActionTypeEnum::WORKS`.
const SELECT: &str = "SELECT b.id, b.building_type_id, b.category_id, b.cell_q, b.cell_r, b.chunk_x, b.chunk_y,
    b.quality, b.condition, b.created_at,
    (extract(epoch FROM now() - b.closed_at) / 86400)::float8 AS days_closed, c.x, c.y, c.angle, c.side, c.largest,
    EXISTS (SELECT 1 FROM actions.scheduled_actions a
        WHERE a.status_id IN (1, 2) AND a.action_type_id IN (5, 6, 7, 9, 10)
        AND a.chunk_x = b.chunk_x AND a.chunk_y = b.chunk_y
        AND a.cell_q = b.cell_q AND a.cell_r = b.cell_r) AS worked
    FROM buildings.buildings_base b LEFT JOIN buildings.building_cells c ON c.building_id = b.id";

/// How a building is used, which tells how fast it wears out.
#[derive(Debug, FromRow)]
pub struct Life {
    pub id: i64,
    /// Since its condition was last counted.
    days: f64,
    pub domain: Option<i64>,
    /// Of the domain.
    pub population: i32,
    /// People with a name are there now.
    pub someone: bool,
    /// Since it was built, enlarged, or last worked in.
    pub days_idle: f64,
}

/// What a building goes through.
pub struct Outside {
    pub lived_in: bool,
    pub winter: bool,
}

/// A building that everyone must see again.
pub struct Changed {
    pub cell: GridCell,
    pub domain: Option<i64>,
    /// Just now.
    pub closed: bool,
}

#[derive(Resource, Clone)]
pub struct BuildingsTable {
    pool: PgPool,
}

impl BuildingsTable {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Whether people built something on a cell, finished or not.
    pub async fn is_built_on(&self, cell: shared::grid::GridCell) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM buildings.buildings_base
                WHERE cell_q = $1 AND cell_r = $2
            )",
        )
        .bind(cell.q)
        .bind(cell.r)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| format!("Erreur DB: {e}"))
    }

    /// Puts a building on its cell, finished or not. A field there refuses it.
    pub async fn insert(db: &mut PgConnection, building: &BuildingData, built: bool) -> Result<(), String> {
        let base = &building.base_data;
        let mut db = db.begin().await.map_err(|e| format!("Erreur DB: {e}"))?;
        // Nobody paints a field there meanwhile.
        hold_land(&mut db).await.map_err(|e| format!("Erreur DB: {e}"))?;
        if is_field(&mut *db, base.cell).await.map_err(|e| format!("Erreur DB: {e}"))? {
            return Err(IS_FIELD.to_string());
        }
        sqlx::query(
            r#"
            INSERT INTO buildings.buildings_base
                (id, building_type_id, category_id, chunk_x, chunk_y, cell_q, cell_r, created_at, quality, condition, is_built)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(base.id as i64)
        .bind(i32::from(base.building_type_id))
        .bind(base.category.to_id())
        .bind(base.chunk.x)
        .bind(base.chunk.y)
        .bind(base.cell.q)
        .bind(base.cell.r)
        .bind(base.created_at as i64)
        .bind(f64::from(base.quality))
        .bind(base.condition)
        .bind(built)
        .execute(&mut *db)
        .await
        .map_err(|e| format!("Failed to create building: {e}"))?;
        if let Some(place) = &base.place {
            Self::insert_place(&mut db, base.id, base.cell, place).await?;
        }
        if let Some(tier) = &base.tiers[0] {
            Self::insert_tier(&mut db, base.id, 1, tier, base.id, base.created_at).await?;
        }
        db.commit().await.map_err(|e| format!("Erreur DB: {e}"))
    }

    /// A size of a building. `action`: the one that builds it, if it is under way; `now` is for
    /// the others.
    pub async fn insert_tier(
        db: &mut PgConnection,
        id: u64,
        size: u8,
        tier: &Tier,
        action: u64,
        now: u64,
    ) -> Result<(), String> {
        let [start, end] = tier.site.unwrap_or([now, now]);
        sqlx::query(
            "INSERT INTO buildings.building_tiers (building_id, tier, wall, roof, action_id, started_at, ends_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id as i64)
        .bind(i16::from(size))
        .bind(tier.wall.piece())
        .bind(tier.roof.piece())
        .bind(tier.site.map(|_| action as i64))
        .bind(start as i64)
        .bind(end as i64)
        .execute(db)
        .await
        .map_err(|e| format!("Failed to add a size: {e}"))?;
        Ok(())
    }

    pub async fn insert_place(db: &mut PgConnection, id: u64, cell: GridCell, place: &Place) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO buildings.building_cells (building_id, cell_q, cell_r, x, y, angle, side, largest)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id as i64)
        .bind(cell.q)
        .bind(cell.r)
        .bind(place.x)
        .bind(place.y)
        .bind(place.angle)
        .bind(i16::from(place.side))
        .bind(i16::from(place.largest))
        .execute(db)
        .await
        .map_err(|e| format!("Failed to place building: {e}"))?;
        Ok(())
    }

    /// The columns of `building_cells`, empty for a dwelling.
    pub fn read_place(row: &PgRow) -> Option<Place> {
        Some(Place {
            x: row.get::<Option<f32>, _>("x")?,
            y: row.get("y"),
            angle: row.get("angle"),
            side: row.get::<i16, _>("side") as i8,
            largest: row.get::<i16, _>("largest") as u8,
        })
    }

    /// The site of an action is finished: a new building, or a larger one.
    pub async fn finish_site(&self, action_id: u64) -> Result<(), String> {
        for query in [
            "UPDATE buildings.building_tiers SET action_id = NULL WHERE action_id = $1",
            "UPDATE buildings.buildings_base SET is_built = true, computed_at = now() WHERE id = $1",
        ] {
            let done = sqlx::query(query).bind(action_id as i64).execute(&self.pool).await;
            done.map_err(|e| format!("Failed to finish site: {e}"))?;
        }
        Ok(())
    }

    /// The site of an action stops: nothing of it is left.
    pub async fn drop_site(db: &mut PgConnection, action_id: u64) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM buildings.building_tiers WHERE action_id = $1")
            .bind(action_id as i64)
            .execute(&mut *db)
            .await?;
        // A building has the number of the action that built its first size.
        sqlx::query("DELETE FROM buildings.buildings_base WHERE id = $1")
            .bind(action_id as i64)
            .execute(db)
            .await?;
        Ok(())
    }

    /// The action that builds something on a cell, if any.
    pub async fn site_on(&self, cell: &GridCell) -> Result<Option<u64>, String> {
        let action: Option<i64> = sqlx::query_scalar(
            "SELECT t.action_id FROM buildings.building_tiers t
             JOIN buildings.buildings_base b ON b.id = t.building_id
             WHERE b.cell_q = $1 AND b.cell_r = $2 AND t.action_id IS NOT NULL",
        )
        .bind(cell.q)
        .bind(cell.r)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("Erreur DB: {e}"))?;
        Ok(action.map(|id| id as u64))
    }

    /// The building goes; what was in it goes back to its lord.
    pub async fn delete_building(&self, building_id: u64) -> Result<(), String> {
        let failed = |e| format!("Failed to delete building: {e}");
        let mut tx = self.pool.begin().await.map_err(failed)?;
        clear_out(&mut tx, building_id).await.map_err(failed)?;
        sqlx::query("DELETE FROM buildings.buildings_base WHERE id = $1")
            .bind(building_id as i64)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        tx.commit().await.map_err(failed)?;

        Ok(())
    }

    /// The buildings of a chunk, and those just past its edge for which its houses make way.
    /// Sites too, except those of the dwellings.
    pub async fn load_chunk_buildings(
        &self,
        chunk_id: &TerrainChunkId,
    ) -> Result<Vec<BuildingData>, sqlx::Error> {
        let rows = sqlx::query(&format!(
            "{SELECT} WHERE (b.is_built OR c.building_id IS NOT NULL) AND (
                (b.chunk_x = $1 AND b.chunk_y = $2)
                OR (c.building_id IS NOT NULL
                    AND b.chunk_x BETWEEN $1 - 1 AND $1 + 1 AND b.chunk_y BETWEEN $2 - 1 AND $2 + 1)
            )"
        ))
        .bind(chunk_id.x)
        .bind(chunk_id.y)
        .fetch_all(&self.pool)
        .await?;
        let mut buildings: Vec<_> = rows.iter().filter_map(Self::read).collect();
        buildings.retain(|b| b.base_data.chunk == *chunk_id || is_near(&b.base_data.cell, chunk_id));
        self.read_tiers(&mut buildings).await?;
        Ok(buildings)
    }

    /// What stands on a cell, finished or not.
    pub async fn load_on(&self, cell: &GridCell) -> Result<Option<BuildingData>, String> {
        let failed = |e: sqlx::Error| format!("Erreur DB: {e}");
        let row = sqlx::query(&format!("{SELECT} WHERE b.cell_q = $1 AND b.cell_r = $2"))
            .bind(cell.q)
            .bind(cell.r)
            .fetch_optional(&self.pool)
            .await
            .map_err(failed)?;
        let mut building: Vec<_> = row.iter().filter_map(Self::read).collect();
        self.read_tiers(&mut building).await.map_err(failed)?;
        Ok(building.pop())
    }

    /// The buildings of a domain under a condition, the worst first. Not those being repaired.
    pub async fn worn(&self, domain: i64, below: f64) -> Result<Vec<BuildingData>, sqlx::Error> {
        let rows = sqlx::query(&format!(
            "{SELECT} JOIN organizations.territory_cells t
                 ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
             WHERE t.organization_id = $1 AND b.is_built AND b.condition < $2 AND NOT EXISTS (
                 SELECT FROM actions.repair_actions r
                 JOIN actions.scheduled_actions a ON a.id = r.action_id
                 WHERE r.building_id = b.id AND a.status_id IN (1, 2))
             ORDER BY b.condition, b.id"
        ))
        .bind(domain)
        .bind(below as f32)
        .fetch_all(&self.pool)
        .await?;
        let mut buildings: Vec<_> = rows.iter().filter_map(Self::read).collect();
        self.read_tiers(&mut buildings).await?;
        Ok(buildings)
    }

    pub async fn worn_one(
        &self,
        db: &mut PgConnection,
        id: u64,
    ) -> Result<Option<BuildingData>, sqlx::Error> {
        let row = sqlx::query(&format!("{SELECT} WHERE b.id = $1 AND b.is_built FOR UPDATE OF b"))
            .bind(id as i64)
            .fetch_optional(&mut *db)
            .await?;
        let mut building: Vec<_> = row.iter().filter_map(Self::read).collect();
        Self::read_tiers_with(db, &mut building).await?;
        Ok(building.pop())
    }

    /// As new again, and open.
    pub async fn restore(db: &mut PgConnection, id: u64) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE buildings.buildings_base
             SET condition = 100, computed_at = now(), closed_at = NULL WHERE id = $1",
        )
        .bind(id as i64)
        .execute(db)
        .await?;
        Ok(())
    }

    /// Wear out all the buildings by the time gone by, when there is an hour of it or more.
    /// `speed` is that of the development mode. Gives those that look different.
    pub async fn wear_out(
        &self,
        speed: f64,
        outside: impl Fn(&[(&BuildingData, &Life)]) -> Vec<Outside>,
    ) -> Result<Vec<Changed>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let late: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM buildings.buildings_base
                 WHERE is_built AND computed_at <= now() - interval '1 hour' / $1)",
        )
        .bind(speed)
        .fetch_one(&mut *tx)
        .await?;
        if !late {
            return Ok(vec![]);
        }
        // Locked first: a repair that ends meanwhile waits for its turn.
        let lives: Vec<Life> = sqlx::query_as(
            "SELECT b.id, (extract(epoch FROM now() - b.computed_at) / 86400)::float8 AS days,
                    t.organization_id AS domain, coalesce(o.population, 0) AS population,
                    EXISTS (SELECT FROM units.units u
                            WHERE u.current_cell_q = b.cell_q AND u.current_cell_r = b.cell_r) AS someone,
                    ((extract(epoch FROM now())::bigint - greatest(b.created_at,
                        (SELECT max(ends_at) FROM buildings.building_tiers WHERE building_id = b.id),
                        (SELECT max(completion_time) FROM actions.scheduled_actions a
                         WHERE a.status_id IN (1, 2, 3) AND a.action_type_id = ANY($1)
                           AND a.chunk_x = b.chunk_x AND a.chunk_y = b.chunk_y
                           AND a.cell_q = b.cell_q AND a.cell_r = b.cell_r))) / 86400.0)::float8 AS days_idle
             FROM buildings.buildings_base b
             LEFT JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
             LEFT JOIN organizations.organizations o ON o.id = t.organization_id
             WHERE b.is_built ORDER BY b.id FOR UPDATE OF b",
        )
        .bind(ActionTypeEnum::WORKS.map(ActionTypeEnum::to_id).to_vec())
        .fetch_all(&mut *tx)
        .await?;
        let rows = sqlx::query(&format!("{SELECT} WHERE b.is_built")).fetch_all(&mut *tx).await?;
        let mut buildings: Vec<_> = rows.iter().filter_map(Self::read).collect();
        Self::read_tiers_with(&mut tx, &mut buildings).await?;
        let buildings: HashMap<i64, BuildingData> =
            buildings.into_iter().map(|b| (b.base_data.id as i64, b)).collect();

        let (mut ids, mut left, mut changed) = (vec![], vec![], vec![]);
        let all: Vec<_> =
            lives.iter().filter_map(|life| Some((buildings.get(&life.id)?, life))).collect();
        for (&(building, life), Outside { lived_in, winter }) in all.iter().zip(outside(&all)) {
            let base = &building.base_data;
            let days = (life.days * speed).min(CATCH_UP_DAYS);
            let before = f64::from(base.condition);
            let now = weather(before, building.materials(), days, lived_in, winter, 0);
            ids.push(life.id);
            left.push(now as f32);
            // A ruin falls a little more at each pass.
            if now.round() != before.round() || now < 1.0 {
                let closed = before >= 1.0 && now < 1.0;
                changed.push(Changed { cell: base.cell, domain: life.domain, closed });
            }
        }
        // The factor of the development mode makes the ruins older too.
        sqlx::query(
            "UPDATE buildings.buildings_base b
             SET condition = t.condition, computed_at = now(),
                 closed_at = CASE WHEN t.condition < 1 THEN coalesce(
                     b.closed_at - (now() - b.computed_at) * ($3::float8 - 1), now()) END
             FROM unnest($1::bigint[], $2::real[]) AS t(id, condition) WHERE b.id = t.id",
        )
        .bind(&ids)
        .bind(&left)
        .bind(speed)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(changed)
    }

    fn read(r: &PgRow) -> Option<BuildingData> {
        let id = r.get::<i64, &str>("id");
        let category_id: i16 = r.get("category_id");
        let building_type_id: i32 = r.get("building_type_id");
        if BuildingTypeEnum::from_id(building_type_id as i16).is_none() {
            tracing::error!("Building {id} is of unknown type {building_type_id}: left out");
            return None;
        }
        let base_data = BuildingBaseData {
            id: id as u64,
            category: BuildingCategoryEnum::from_id(category_id).unwrap_or(BuildingCategoryEnum::Unknown),
            building_type_id: building_type_id as i16,
            cell: GridCell { q: r.get("cell_q"), r: r.get("cell_r") },
            place: Self::read_place(r),
            tiers: [None; 3],
            worked: r.get("worked"),
            chunk: TerrainChunkId { x: r.get("chunk_x"), y: r.get("chunk_y") },
            quality: r.get::<f64, &str>("quality") as f32,
            condition: r.get("condition"),
            lost: r.get::<Option<f64>, _>("days_closed").map_or(0, |days| ruin(days) as u16),
            created_at: (r.get::<i64, &str>("created_at")) as u64,
        };
        Some(BuildingData { base_data })
    }

    async fn read_tiers(&self, buildings: &mut [BuildingData]) -> Result<(), sqlx::Error> {
        Self::read_tiers_with(&mut *self.pool.acquire().await?, buildings).await
    }

    async fn read_tiers_with(
        db: &mut PgConnection,
        buildings: &mut [BuildingData],
    ) -> Result<(), sqlx::Error> {
        let ids: Vec<i64> = buildings.iter().map(|b| b.base_data.id as i64).collect();
        let rows = sqlx::query("SELECT * FROM buildings.building_tiers WHERE building_id = ANY($1)")
            .bind(ids)
            .fetch_all(db)
            .await?;
        let mut tiers: HashMap<i64, [Option<Tier>; 3]> = HashMap::new();
        for row in rows {
            let (id, size): (i64, i16) = (row.get("building_id"), row.get("tier"));
            let (wall, roof): (&str, &str) = (row.get("wall"), row.get("roof"));
            let (Some(wall), Some(roof)) = (Wall::named(wall), Roof::named(roof)) else {
                tracing::error!("Building {id}: unknown materials {wall}, {roof}: size {size} left out");
                continue;
            };
            let times = [row.get::<i64, _>("started_at") as u64, row.get::<i64, _>("ends_at") as u64];
            let site = row.get::<Option<i64>, _>("action_id").map(|_| times);
            tiers.entry(id).or_default()[size as usize - 1] = Some(Tier { wall, roof, site });
        }
        for building in buildings {
            let base = &mut building.base_data;
            base.tiers = tiers.get(&(base.id as i64)).copied().unwrap_or_default();
        }
        Ok(())
    }

    /// Get building type at a specific cell
    pub async fn get_building_type_at_cell(
        &self,
        cell: &GridCell,
    ) -> Result<Option<BuildingTypeEnum>, String> {
        let result = sqlx::query(
            r#"
            SELECT bt.id as building_type_id
            FROM buildings.buildings_base b
            INNER JOIN buildings.building_types bt ON b.building_type_id = bt.id
            WHERE b.cell_q = $1 AND b.cell_r = $2 AND b.is_built = true
            "#,
        )
        .bind(cell.q)
        .bind(cell.r)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("Failed to get building type at cell: {}", e))?;

        if let Some(row) = result {
            let building_type_id = row.get::<i32, _>("building_type_id");
            Ok(BuildingTypeEnum::from_id(building_type_id as i16))
        } else {
            Ok(None)
        }
    }
}
