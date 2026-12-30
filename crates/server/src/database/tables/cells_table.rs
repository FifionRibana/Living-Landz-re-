use bevy::prelude::*;

use shared::{
    BiomeTypeEnum, Forest, ShoreType, TerrainChunkId, grid::{CellData, GridCell}
};
use sqlx::{PgPool, Row, postgres::PgRow};

#[derive(Resource, Clone)]
pub struct CellsTable {
    pool: PgPool,
}

impl CellsTable {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn save_cells(&self, cells: &[CellData]) -> Result<(), sqlx::Error> {
        // Sort by (q, r) to prevent deadlocks: concurrent transactions that lock
        // rows in the same order cannot create lock cycles.
        let mut sorted = cells.to_vec();
        sorted.sort_by_key(|c| (c.cell.q, c.cell.r));

        const BATCH_SIZE: usize = 1000;
        let chunks: Vec<_> = sorted.chunks(BATCH_SIZE).collect();
        println!("Inserting {} cells in {} chunks", sorted.len(), chunks.len());

        let mut tx = self.pool.begin().await?;
        for chunk in chunks {
            let mut query_builder = sqlx::QueryBuilder::new(
                "INSERT INTO terrain.cells (q, r, chunk_x, chunk_y, biome_id, shore_type,
                 tree_type_id, companion_1_id, companion_2_id, tree_density, tree_age)",
            );

            query_builder.push_values(chunk.iter(), |mut b, cell_data| {
                let forest = cell_data.forest;
                let species = |i: usize| forest.map(|f| f.species[i]).filter(|id| *id != 0);
                b.push_bind(cell_data.cell.q)
                    .push_bind(cell_data.cell.r)
                    .push_bind(cell_data.chunk.x)
                    .push_bind(cell_data.chunk.y)
                    .push_bind(cell_data.biome.to_id())
                    .push_bind(cell_data.shore_type.to_id())
                    .push_bind(species(0))
                    .push_bind(species(1))
                    .push_bind(species(2))
                    .push_bind(forest.map(|f| f.density))
                    .push_bind(forest.map(|f| f.age));
            });

            query_builder.push(
                "ON CONFLICT (q, r) DO UPDATE SET chunk_x = EXCLUDED.chunk_x, chunk_y = EXCLUDED.chunk_y, biome_id = EXCLUDED.biome_id, shore_type = EXCLUDED.shore_type,
                 tree_type_id = EXCLUDED.tree_type_id, companion_1_id = EXCLUDED.companion_1_id, companion_2_id = EXCLUDED.companion_2_id,
                 tree_density = EXCLUDED.tree_density, tree_age = EXCLUDED.tree_age"
            );

            query_builder.build().execute(&mut *tx).await?;
        }
        tx.commit().await?;

        Ok(())
    }

    pub async fn load_chunk_cells(
        &self,
        chunk_id: &TerrainChunkId,
    ) -> Result<Vec<CellData>, sqlx::Error> {
        let rows = sqlx::query("SELECT * FROM terrain.cells WHERE chunk_x = $1 AND chunk_y = $2")
            .bind(chunk_id.x)
            .bind(chunk_id.y)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(Self::cell_of).collect())
    }

    pub async fn load_all_cells(&self) -> Result<Vec<CellData>, sqlx::Error> {
        let rows = sqlx::query("SELECT * FROM terrain.cells").fetch_all(&self.pool).await?;
        Ok(rows.iter().map(Self::cell_of).collect())
    }

    fn cell_of(r: &PgRow) -> CellData {
        let species = |column| r.get::<Option<i16>, _>(column).unwrap_or(0);
        CellData {
            biome: BiomeTypeEnum::from_id(r.get("biome_id")).unwrap_or(BiomeTypeEnum::Undefined),
            cell: GridCell { q: r.get("q"), r: r.get("r") },
            chunk: TerrainChunkId { x: r.get("chunk_x"), y: r.get("chunk_y") },
            shore_type: ShoreType::from_id(r.get("shore_type")),
            forest: r.get::<Option<i16>, _>("tree_type_id").map(|main| Forest {
                species: [main, species("companion_1_id"), species("companion_2_id")],
                density: r.get::<Option<f32>, _>("tree_density").unwrap_or(0.0),
                age: species("tree_age"),
            }),
        }
    }

    /// Get biome type at a specific cell
    pub async fn get_biome_at_cell(&self, cell: &GridCell) -> Result<Option<BiomeTypeEnum>, String> {
        let result = sqlx::query(
            r#"
            SELECT biome_id
            FROM terrain.cells
            WHERE q = $1 AND r = $2
            "#,
        )
        .bind(cell.q)
        .bind(cell.r)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("Failed to get biome at cell: {}", e))?;

        if let Some(row) = result {
            let biome_id = row.get::<i16, _>("biome_id");
            Ok(BiomeTypeEnum::from_id(biome_id))
        } else {
            Ok(None)
        }
    }
}
