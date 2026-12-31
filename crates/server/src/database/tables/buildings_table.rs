use std::collections::HashMap;

use bevy::prelude::*;

use shared::kit::{Roof, Wall};
use shared::land::Place;
use shared::{
    BuildingBaseData, BuildingCategoryEnum, BuildingData, BuildingTypeEnum, TerrainChunkId, Tier,
    grid::GridCell,
};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Row};

use crate::world::placement::is_near;

/// A building and its place, before its sizes.
/// `worked`: a craft, a harvest or a training is under way there, see `ActionTypeEnum::is_work`.
const SELECT: &str = "SELECT b.id, b.building_type_id, b.category_id, b.cell_q, b.cell_r, b.chunk_x, b.chunk_y,
    b.quality, b.durability, b.damage, b.created_at, c.x, c.y, c.angle, c.side, c.largest,
    EXISTS (SELECT 1 FROM actions.scheduled_actions a
        WHERE a.status_id IN (1, 2) AND a.action_type_id IN (5, 6, 7)
        AND a.chunk_x = b.chunk_x AND a.chunk_y = b.chunk_y
        AND a.cell_q = b.cell_q AND a.cell_r = b.cell_r) AS worked
    FROM buildings.buildings_base b LEFT JOIN buildings.building_cells c ON c.building_id = b.id";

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

    /// Puts a building on its cell, finished or not.
    pub async fn insert(db: &mut PgConnection, building: &BuildingData, built: bool) -> Result<(), String> {
        let base = &building.base_data;
        sqlx::query(
            r#"
            INSERT INTO buildings.buildings_base
                (id, building_type_id, category_id, chunk_x, chunk_y, cell_q, cell_r, created_at, quality, durability, damage, is_built)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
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
        .bind(f64::from(base.durability))
        .bind(f64::from(base.damage))
        .bind(built)
        .execute(&mut *db)
        .await
        .map_err(|e| format!("Failed to create building: {e}"))?;
        if let Some(place) = &base.place {
            Self::insert_place(db, base.id, base.cell, place).await?;
        }
        if let Some(tier) = &base.tiers[0] {
            Self::insert_tier(db, base.id, 1, tier, base.id, base.created_at).await?;
        }
        Ok(())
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
            "UPDATE buildings.buildings_base SET is_built = true WHERE id = $1",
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

    /// Supprime un bâtiment (en cas d'échec de construction)
    pub async fn delete_building(&self, building_id: u64) -> Result<(), String> {
        // Supprime d'abord les données spécifiques - cascade devrait le faire
        // mais on peut être explicite
        sqlx::query(
            r#"
            DELETE FROM buildings.buildings_base
            WHERE id = $1
            "#,
        )
        .bind(building_id as i64)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("Failed to delete building: {}", e))?;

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

    fn read(r: &PgRow) -> Option<BuildingData> {
        let id = r.get::<i64, &str>("id");
        let category_id: i16 = r.try_get("category_id").unwrap_or(0);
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
            durability: r.get::<f64, &str>("durability") as f32,
            damage: r.get::<f64, &str>("damage") as f32,
            created_at: (r.get::<i64, &str>("created_at")) as u64,
        };
        Some(BuildingData { base_data })
    }

    async fn read_tiers(&self, buildings: &mut [BuildingData]) -> Result<(), sqlx::Error> {
        let ids: Vec<i64> = buildings.iter().map(|b| b.base_data.id as i64).collect();
        let rows = sqlx::query("SELECT * FROM buildings.building_tiers WHERE building_id = ANY($1)")
            .bind(ids)
            .fetch_all(&self.pool)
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
