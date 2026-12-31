use bevy::prelude::*;

use shared::land::Place;
use shared::{
    BuildingBaseData, BuildingCategoryEnum, BuildingData, BuildingTypeEnum, TerrainChunkId,
    grid::GridCell,
};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Row};

use crate::world::placement::is_near;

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
        match &base.place {
            Some(place) => Self::insert_place(db, base.id, base.cell, place).await,
            None => Ok(()),
        }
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

    /// Marque un bâtiment comme construit
    pub async fn mark_building_as_built(&self, building_id: u64) -> Result<(), String> {
        sqlx::query(
            r#"
            UPDATE buildings.buildings_base
            SET is_built = true
            WHERE id = $1
            "#,
        )
        .bind(building_id as i64)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("Failed to mark building as built: {}", e))?;

        Ok(())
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
    pub async fn load_chunk_buildings(
        &self,
        chunk_id: &TerrainChunkId,
    ) -> Result<Vec<BuildingData>, sqlx::Error> {
        let mut buildings = Vec::new();

        let base_buildings_rows = sqlx::query(
            r#"
            SELECT
                b.id, b.building_type_id, b.category_id,
                b.cell_q, b.cell_r, b.chunk_x, b.chunk_y,
                b.quality, b.durability, b.damage, b.created_at,
                c.x, c.y, c.angle, c.side, c.largest
            FROM buildings.buildings_base b
            LEFT JOIN buildings.building_cells c ON c.building_id = b.id
            WHERE b.is_built AND (
                (b.chunk_x = $1 AND b.chunk_y = $2)
                OR (c.building_id IS NOT NULL
                    AND b.chunk_x BETWEEN $1 - 1 AND $1 + 1 AND b.chunk_y BETWEEN $2 - 1 AND $2 + 1)
            )
        "#,
        )
        .bind(chunk_id.x)
        .bind(chunk_id.y)
        .fetch_all(&self.pool)
        .await?;

        for r in base_buildings_rows {
            let id = r.get::<i64, &str>("id");
            let cell = GridCell { q: r.get("cell_q"), r: r.get("cell_r") };
            let chunk = TerrainChunkId { x: r.get("chunk_x"), y: r.get("chunk_y") };
            if chunk != *chunk_id && !is_near(&cell, chunk_id) {
                continue;
            }
            let category_id: i16 = r.try_get("category_id").unwrap_or(0);
            let category =
                BuildingCategoryEnum::from_id(category_id).unwrap_or(BuildingCategoryEnum::Unknown);
            let building_type_id: i32 = r.get("building_type_id");
            if BuildingTypeEnum::from_id(building_type_id as i16).is_none() {
                tracing::error!("Building {id} is of unknown type {building_type_id}: left out");
                continue;
            }

            let base_data = BuildingBaseData {
                id: id as u64,
                category,
                building_type_id: building_type_id as i16,
                cell,
                place: Self::read_place(&r),
                chunk,
                quality: r.get::<f64, &str>("quality") as f32,
                durability: r.get::<f64, &str>("durability") as f32,
                damage: r.get::<f64, &str>("damage") as f32,
                created_at: (r.get::<i64, &str>("created_at")) as u64,
            };

            buildings.push(BuildingData { base_data });
        }

        Ok(buildings)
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
