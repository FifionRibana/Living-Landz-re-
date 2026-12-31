use bevy::prelude::*;

use shared::{
    BuildingBaseData, BuildingCategoryEnum, BuildingData, BuildingTypeEnum, TerrainChunkId,
    grid::GridCell,
};
use sqlx::{PgPool, Row};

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

    /// Crée un nouveau bâtiment en construction
    pub async fn create_building(&self, building_data: &BuildingData) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("Failed to begin transaction: {}", e))?;

        // Insert into buildings_base
        let building_type_id = building_data.base_data.building_type_id as i32;

        sqlx::query(
            r#"
            INSERT INTO buildings.buildings_base
                (id, building_type_id, category_id, chunk_x, chunk_y, cell_q, cell_r, created_at, quality, durability, damage, is_built)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            "#,
        )
        .bind(building_data.base_data.id as i64)
        .bind(building_type_id)
        .bind(building_data.base_data.category.to_id())
        .bind(building_data.base_data.chunk.x)
        .bind(building_data.base_data.chunk.y)
        .bind(building_data.base_data.cell.q)
        .bind(building_data.base_data.cell.r)
        .bind(building_data.base_data.created_at as i64)
        .bind(building_data.base_data.quality as f64)
        .bind(building_data.base_data.durability as f64)
        .bind(building_data.base_data.damage as f64)
        .bind(false)    // is_built = false (en construction)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to create building: {}", e))?;

        tx.commit()
            .await
            .map_err(|e| format!("Failed to commit transaction: {}", e))?;

        Ok(())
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

    pub async fn load_chunk_buildings(
        &self,
        chunk_id: &TerrainChunkId,
    ) -> Result<Vec<BuildingData>, sqlx::Error> {
        let mut buildings = Vec::new();

        let base_buildings_rows = sqlx::query(
            r#"
            SELECT
                b.id, b.building_type_id, b.category_id,
                b.cell_q, b.cell_r,
                b.quality, b.durability, b.damage, b.created_at
            FROM buildings.buildings_base b
            WHERE chunk_x = $1 AND chunk_y = $2 AND is_built = true
        "#,
        )
        .bind(chunk_id.x)
        .bind(chunk_id.y)
        .fetch_all(&self.pool)
        .await?;

        for r in base_buildings_rows {
            let id = r.get::<i64, &str>("id");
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
                cell: GridCell {
                    q: r.get("cell_q"),
                    r: r.get("cell_r"),
                },
                chunk: *chunk_id,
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
