//! The cultivated cells: `farming.fields`, one row for each.

use shared::TerrainChunkId;
use shared::farming::Field;
use shared::grid::GridCell;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgExecutor, PgPool, Row};

const COLUMNS: &str = "cell_q, cell_r, chunk_x, chunk_y, crop_id, farm_id, row_angle, state, growth,
     care, fertility, waiting_days, age_days, eaten, fenced, rotation,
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
        eaten: row.try_get("eaten")?,
        fenced: row.try_get("fenced")?,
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

/// The fields where something grows, all over the world.
pub async fn all_crops(pool: &PgPool) -> Result<Vec<Field>, sqlx::Error> {
    let fields = format!("SELECT {COLUMNS} FROM farming.fields WHERE crop_id IS NOT NULL");
    let rows = sqlx::query(&fields).fetch_all(pool).await?;
    rows.into_iter().map(read).collect()
}

/// The fields of the farm on a cell.
pub async fn fields_of(db: &mut PgConnection, farm: GridCell) -> Result<Vec<Field>, sqlx::Error> {
    let fields = format!(
        "SELECT {COLUMNS} FROM farming.fields WHERE farm_id = (
             SELECT id FROM buildings.buildings_base WHERE cell_q = $1 AND cell_r = $2)
         ORDER BY cell_q, cell_r"
    );
    let rows = sqlx::query(&fields).bind(farm.q).bind(farm.r).fetch_all(db).await?;
    rows.into_iter().map(read).collect()
}

/// The fields where others than these people are at work.
pub async fn fields_at_work(db: &mut PgConnection, people: &[u64]) -> Result<Vec<GridCell>, sqlx::Error> {
    let cells: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT f.cell_q, f.cell_r FROM actions.farm_actions f
         JOIN actions.scheduled_actions a ON a.id = f.action_id
         WHERE a.status_id IN (1, 2) AND EXISTS (
             SELECT FROM units.units u WHERE u.working_on_action_id = a.id AND u.id <> ALL ($1))",
    )
    .bind(people.iter().map(|&id| id as i64).collect::<Vec<_>>())
    .fetch_all(db)
    .await?;
    Ok(cells.into_iter().map(|(q, r)| GridCell { q, r }).collect())
}

/// What a farm has to see to besides its works: the fields at rest of a domain, and those whose
/// farm is gone.
pub async fn fields_to_see(db: &mut PgConnection, domain: u64) -> Result<Vec<GridCell>, sqlx::Error> {
    let cells: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT f.cell_q, f.cell_r FROM farming.fields f
         LEFT JOIN buildings.buildings_base b ON b.id = f.farm_id
         JOIN organizations.territory_cells t
           ON (t.cell_q, t.cell_r) = (coalesce(b.cell_q, f.cell_q), coalesce(b.cell_r, f.cell_r))
         WHERE t.organization_id = $1
           AND ((f.crop_id IS NULL AND f.rotation <> '{}') OR (f.crop_id IS NOT NULL AND b.id IS NULL))
         ORDER BY 1, 2",
    )
    .bind(domain as i64)
    .fetch_all(db)
    .await?;
    Ok(cells.into_iter().map(|(q, r)| GridCell { q, r }).collect())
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
             state, growth, care, fertility, waiting_days, age_days, rotation, computed_at,
             eaten, fenced)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, to_timestamp($15), $16, $17)
         ON CONFLICT (cell_q, cell_r) DO UPDATE SET
             crop_id = EXCLUDED.crop_id, farm_id = EXCLUDED.farm_id, row_angle = EXCLUDED.row_angle,
             state = EXCLUDED.state, growth = EXCLUDED.growth, care = EXCLUDED.care,
             fertility = EXCLUDED.fertility, waiting_days = EXCLUDED.waiting_days,
             age_days = EXCLUDED.age_days, rotation = EXCLUDED.rotation,
             computed_at = EXCLUDED.computed_at, eaten = EXCLUDED.eaten, fenced = EXCLUDED.fenced",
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
    .bind(field.eaten)
    .bind(field.fenced)
    .execute(db)
    .await?;
    Ok(())
}

/// Wild animals ate these parts of the harvests to come. Gives the fields as they are now.
pub async fn eat(pool: &PgPool, eaten: &[(GridCell, f64)]) -> Result<Vec<Field>, sqlx::Error> {
    let fields = format!(
        "UPDATE farming.fields f SET eaten = least(f.eaten + e.part, 1)
         FROM unnest($1::int[], $2::int[], $3::float8[]) AS e (q, r, part)
         WHERE f.cell_q = e.q AND f.cell_r = e.r AND f.state = 'sown' RETURNING {COLUMNS}"
    );
    let rows = sqlx::query(&fields)
        .bind(eaten.iter().map(|(cell, _)| cell.q).collect::<Vec<_>>())
        .bind(eaten.iter().map(|(cell, _)| cell.r).collect::<Vec<_>>())
        .bind(eaten.iter().map(|(_, part)| *part).collect::<Vec<_>>())
        .fetch_all(pool)
        .await?;
    rows.into_iter().map(read).collect()
}
