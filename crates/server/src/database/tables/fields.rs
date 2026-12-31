//! The cultivated cells: `farming.fields`, one row for each.

use shared::TerrainChunkId;
use shared::farming::Field;
use shared::grid::GridCell;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgExecutor, Row};

const COLUMNS: &str = "cell_q, cell_r, chunk_x, chunk_y, crop_id, farm_id, row_angle, state, growth,
     care, fertility, waiting_days, age_days, rotation,
     extract(epoch FROM computed_at)::float8 AS computed_at";

fn read(row: PgRow) -> Result<Field, sqlx::Error> {
    Ok(Field {
        cell: GridCell { q: row.try_get("cell_q")?, r: row.try_get("cell_r")? },
        chunk: TerrainChunkId { x: row.try_get("chunk_x")?, y: row.try_get("chunk_y")? },
        crop: row.try_get("crop_id")?,
        farm: row.try_get::<Option<i64>, _>("farm_id")?.map(|id| id as u64),
        row_angle: row.try_get("row_angle")?,
        state: row.try_get("state")?,
        growth: row.try_get("growth")?,
        care: row.try_get("care")?,
        fertility: row.try_get("fertility")?,
        waiting_days: row.try_get("waiting_days")?,
        age_days: row.try_get("age_days")?,
        rotation: row.try_get("rotation")?,
        computed_at: row.try_get("computed_at")?,
    })
}

/// The fields of a chunk, as they were when each was last computed.
pub async fn load_fields(db: &mut PgConnection, chunk: TerrainChunkId) -> Result<Vec<Field>, sqlx::Error> {
    let fields = format!(
        "SELECT {COLUMNS} FROM farming.fields WHERE chunk_x = $1 AND chunk_y = $2 ORDER BY cell_q, cell_r"
    );
    let rows = sqlx::query(&fields).bind(chunk.x).bind(chunk.y).fetch_all(db).await?;
    rows.into_iter().map(read).collect()
}

/// The field on a cell. Nobody else changes it until the end of the transaction.
pub async fn hold_field(db: &mut PgConnection, cell: GridCell) -> Result<Option<Field>, sqlx::Error> {
    let field =
        format!("SELECT {COLUMNS} FROM farming.fields WHERE cell_q = $1 AND cell_r = $2 FOR UPDATE");
    let row = sqlx::query(&field).bind(cell.q).bind(cell.r).fetch_optional(db).await?;
    row.map(read).transpose()
}

/// Why nothing can be built there.
pub const IS_FIELD: &str = "Il y a un champ sur cette case : rendez-la d'abord à l'herbe";

/// Whether a cell is cultivated, rather than given back to the grass: see `Field::is_left`.
pub async fn is_field<'a>(db: impl PgExecutor<'a>, cell: GridCell) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM farming.fields WHERE cell_q = $1 AND cell_r = $2
             AND (crop_id IS NOT NULL OR farm_id IS NOT NULL OR rotation <> '{}'))",
    )
    .bind(cell.q)
    .bind(cell.r)
    .fetch_one(db)
    .await
}

/// A cell carries a field or a building, never both: whoever puts one there calls this first.
/// The others wait for the end of the transaction.
pub async fn hold_land(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    // Any number that nothing else holds.
    sqlx::query("SELECT pg_advisory_xact_lock(7001)").execute(db).await.map(|_| ())
}

/// Write a field, new or not.
pub async fn save_field(db: &mut PgConnection, field: &Field) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO farming.fields (cell_q, cell_r, chunk_x, chunk_y, crop_id, farm_id, row_angle,
             state, growth, care, fertility, waiting_days, age_days, rotation, computed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, to_timestamp($15))
         ON CONFLICT (cell_q, cell_r) DO UPDATE SET
             crop_id = EXCLUDED.crop_id, farm_id = EXCLUDED.farm_id, row_angle = EXCLUDED.row_angle,
             state = EXCLUDED.state, growth = EXCLUDED.growth, care = EXCLUDED.care,
             fertility = EXCLUDED.fertility, waiting_days = EXCLUDED.waiting_days,
             age_days = EXCLUDED.age_days, rotation = EXCLUDED.rotation,
             computed_at = EXCLUDED.computed_at",
    )
    .bind(field.cell.q)
    .bind(field.cell.r)
    .bind(field.chunk.x)
    .bind(field.chunk.y)
    .bind(field.crop)
    .bind(field.farm.map(|id| id as i64))
    .bind(field.row_angle)
    .bind(field.state)
    .bind(field.growth)
    .bind(field.care)
    .bind(field.fertility)
    .bind(field.waiting_days)
    .bind(field.age_days)
    .bind(&field.rotation)
    .bind(field.computed_at)
    .execute(db)
    .await?;
    Ok(())
}
