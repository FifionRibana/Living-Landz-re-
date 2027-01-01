//! The wild animals of the zones: `wildlife.populations`, a row for each species.

use std::collections::{HashMap, HashSet};

use shared::grid::GridCell;
use shared::wildlife::{Species, WILDLIFE, Zone};
use sqlx::PgConnection;

/// The numbers written for a zone, by species. A species without one is as many as the land
/// feeds.
#[derive(Debug, Default)]
pub struct Written {
    pub count: HashMap<i16, f64>,
    /// Whole days gone by since.
    pub days: i32,
}

/// What is written of a zone and of those around it.
pub async fn load_populations(
    db: &mut PgConnection,
    zone: Zone,
) -> Result<HashMap<Zone, Written>, sqlx::Error> {
    let rows: Vec<(i32, i32, i16, f64, i32)> = sqlx::query_as(
        "SELECT zone_x, zone_y, species_id, count, greatest(current_date - computed_on, 0)
         FROM wildlife.populations
         WHERE zone_x BETWEEN $1 - 1 AND $1 + 1 AND zone_y BETWEEN $2 - 1 AND $2 + 1",
    )
    .bind(zone.x)
    .bind(zone.y)
    .fetch_all(db)
    .await?;
    let mut zones: HashMap<Zone, Written> = HashMap::new();
    for (x, y, species, count, days) in rows {
        let written = zones.entry(Zone { x, y }).or_default();
        written.count.insert(species, count);
        written.days = days;
    }
    Ok(zones)
}

/// Writes how many there are today, in the order of the species.
pub async fn save_population(
    db: &mut PgConnection,
    zone: Zone,
    species: &[Species],
    count: &[f64],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO wildlife.populations (zone_x, zone_y, species_id, count)
         SELECT $1, $2, * FROM unnest($3::smallint[], $4::float8[])
         ON CONFLICT (zone_x, zone_y, species_id)
         DO UPDATE SET count = EXCLUDED.count, computed_on = EXCLUDED.computed_on",
    )
    .bind(zone.x)
    .bind(zone.y)
    .bind(species.iter().map(|one| one.id).collect::<Vec<_>>())
    .bind(count)
    .execute(db)
    .await
    .map(|_| ())
}

/// The cells of a zone that people took from the animals: buildings, and fields not given back
/// to the grass.
pub async fn taken_cells(db: &mut PgConnection, zone: Zone) -> Result<HashSet<GridCell>, sqlx::Error> {
    let side = WILDLIFE.zone_cells;
    // The row of a cell on the map, as in `Zone::of`: a shift rounds down.
    let cells: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT cell_q, cell_r FROM (
             SELECT cell_q, cell_r FROM buildings.building_cells
             UNION SELECT cell_q, cell_r FROM farming.fields
             WHERE crop_id IS NOT NULL OR farm_id IS NOT NULL OR rotation <> '{}') taken
         WHERE cell_q >= $1 AND cell_q < $1 + $3
           AND cell_r + (cell_q >> 1) >= $2 AND cell_r + (cell_q >> 1) < $2 + $3",
    )
    .bind(zone.x * side)
    .bind(zone.y * side)
    .bind(side)
    .fetch_all(db)
    .await?;
    Ok(cells.into_iter().map(|(q, r)| GridCell { q, r }).collect())
}
