use shared::grid::GridCell;
use sqlx::PgPool;

/// The territory zones that belong to a domain. Their cells are computed by `shared::voronoi`.
pub struct VoronoiZonesTable {
    pool: PgPool,
}

impl VoronoiZonesTable {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The id of the zone around a seed, created the first time it is asked for.
    pub async fn zone_id(&self, seed: GridCell) -> Result<i64, String> {
        sqlx::query_scalar(
            r#"
            INSERT INTO terrain.voronoi_zones (seed_cell_q, seed_cell_r, biome_type)
            VALUES ($1, $2, $3)
            ON CONFLICT (seed_cell_q, seed_cell_r) DO UPDATE SET seed_cell_q = EXCLUDED.seed_cell_q
            RETURNING id
            "#,
        )
        .bind(seed.q)
        .bind(seed.r)
        .bind(shared::BiomeTypeEnum::Grassland as i32)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| format!("Failed to save a territory zone: {e}"))
    }

    /// Whether no domain holds any of these cells.
    pub async fn are_free(&self, cells: &[GridCell]) -> Result<bool, String> {
        let qs: Vec<i32> = cells.iter().map(|c| c.q).collect();
        let rs: Vec<i32> = cells.iter().map(|c| c.r).collect();
        sqlx::query_scalar(
            r#"
            SELECT NOT EXISTS (
                SELECT 1 FROM organizations.territory_cells tc
                JOIN unnest($1::int[], $2::int[]) AS t(q, r)
                    ON tc.cell_q = t.q AND tc.cell_r = t.r
            )
            "#,
        )
        .bind(&qs)
        .bind(&rs)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| format!("Failed to check the territory: {e}"))
    }
}
