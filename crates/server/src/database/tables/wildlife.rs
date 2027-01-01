//! The wild animals: `wildlife.populations`, a row for each species of a zone, and
//! `wildlife.herds`, whose animals are already counted in the zone of their den.

use std::collections::{HashMap, HashSet};

use shared::grid::GridCell;
use shared::ProfessionEnum;
use shared::wildlife::{Eye, Folk, Herd, Mood, ORDINARY_EYE, Species, WILDLIFE, Zone};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Row};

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

/// The herds as they were written. They go on from `now`.
pub async fn load_herds(pool: &PgPool, now: f64) -> Result<Vec<Herd>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT species_id, count, cell_q, cell_r, den_q, den_r, hunger, avoids, trace FROM wildlife.herds ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .enumerate()
        .map(|(i, row)| {
            Ok(Herd {
                id: 0,
                species: row.try_get("species_id")?,
                count: row.try_get::<i16, _>("count")? as u16,
                cell: GridCell { q: row.try_get("cell_q")?, r: row.try_get("cell_r")? },
                den: GridCell { q: row.try_get("den_q")?, r: row.try_get("den_r")? },
                hunger: row.try_get("hunger")?,
                mood: Mood::Rest,
                trace: row.try_get::<Json<_>, _>("trace")?.0,
                avoids: row.try_get::<Json<_>, _>("avoids")?.0,
                // Not all at the same time: one a second, for five minutes.
                arrives_at: now + (i % 300) as f64,
                hunts_at: 0.0,
            })
        })
        .collect()
}

/// Writes the numbers of some zones, and all the herds in place of the former ones.
pub async fn save_wildlife<'a>(
    pool: &PgPool,
    species: &[Species],
    zones: impl Iterator<Item = (&'a Zone, &'a Vec<f64>)>,
    herds: &[Herd],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    for (zone, count) in zones {
        save_population(&mut tx, *zone, species, count).await?;
    }
    sqlx::query("DELETE FROM wildlife.herds").execute(&mut *tx).await?;
    let each = |of: fn(&Herd) -> i32| herds.iter().map(of).collect::<Vec<i32>>();
    sqlx::query(
        "INSERT INTO wildlife.herds (species_id, count, zone_x, zone_y, cell_q, cell_r, den_q, den_r,
             hunger, avoids, trace)
         SELECT * FROM unnest($1::smallint[], $2::smallint[], $3::int[], $4::int[], $5::int[], $6::int[],
             $7::int[], $8::int[], $9::float8[], $10::jsonb[], $11::jsonb[])",
    )
    .bind(herds.iter().map(|herd| herd.species).collect::<Vec<_>>())
    .bind(herds.iter().map(|herd| herd.count as i16).collect::<Vec<_>>())
    .bind(each(|herd| herd.home().x))
    .bind(each(|herd| herd.home().y))
    .bind(each(|herd| herd.cell.q))
    .bind(each(|herd| herd.cell.r))
    .bind(each(|herd| herd.den.q))
    .bind(each(|herd| herd.den.r))
    .bind(herds.iter().map(|herd| herd.hunger).collect::<Vec<_>>())
    .bind(herds.iter().map(|herd| Json(&herd.avoids)).collect::<Vec<_>>())
    .bind(herds.iter().map(|herd| Json(&herd.trace)).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Where people are, and how many. Children and the dead have no cell.
pub async fn all_folk(pool: &PgPool) -> Result<Vec<Folk>, sqlx::Error> {
    let cells: Vec<(i32, i32, i64)> = sqlx::query_as(
        "SELECT current_cell_q, current_cell_r, count(*) FROM units.units
         WHERE current_cell_q IS NOT NULL AND current_cell_r IS NOT NULL GROUP BY 1, 2",
    )
    .fetch_all(pool)
    .await?;
    Ok(cells
        .into_iter()
        .map(|(q, r, count)| Folk { cell: GridCell { q, r }, count: count as u32, torch: false })
        .collect())
}

/// The eyes of the people of some players: their lord, and the members of their domain.
pub async fn eyes(pool: &PgPool, players: &[u64]) -> Result<HashMap<u64, Vec<Eye>>, sqlx::Error> {
    let rows: Vec<(i64, i32, i32, Option<i32>, i16)> = sqlx::query_as(
        "WITH lords AS (SELECT id, player_id FROM units.units WHERE is_lord AND player_id = ANY($1)),
         theirs AS (
             SELECT player_id, id AS unit_id FROM lords
             UNION SELECT l.player_id, m.unit_id FROM lords l
             JOIN organizations.organizations o ON o.leader_unit_id = l.id AND o.organization_type_id BETWEEN 1 AND 19
             JOIN organizations.members m ON m.organization_id = o.id)
         SELECT t.player_id, u.current_cell_q, u.current_cell_r, s.perception::int, u.profession_id::smallint
         FROM theirs t JOIN units.units u ON u.id = t.unit_id
         LEFT JOIN units.unit_base_stats s ON s.unit_id = u.id
         WHERE u.current_cell_q IS NOT NULL AND u.current_cell_r IS NOT NULL",
    )
    .bind(players.iter().map(|id| *id as i64).collect::<Vec<_>>())
    .fetch_all(pool)
    .await?;
    let readers = [ProfessionEnum::Hunter, ProfessionEnum::Scout].map(|job| job.to_id());
    let mut eyes: HashMap<u64, Vec<Eye>> = HashMap::new();
    for (player, q, r, perception, job) in rows {
        eyes.entry(player as u64).or_default().push(Eye {
            cell: GridCell { q, r },
            perception: perception.unwrap_or(ORDINARY_EYE),
            reads_tracks: readers.contains(&job),
        });
    }
    Ok(eyes)
}

/// The land of every domain.
pub async fn all_land(pool: &PgPool) -> Result<Vec<GridCell>, sqlx::Error> {
    let cells: Vec<(i32, i32)> =
        sqlx::query_as("SELECT cell_q, cell_r FROM organizations.territory_cells").fetch_all(pool).await?;
    Ok(cells.into_iter().map(|(q, r)| GridCell { q, r }).collect())
}

/// The cells of every building, with its type.
pub async fn all_places(pool: &PgPool) -> Result<Vec<(GridCell, i16)>, sqlx::Error> {
    let cells: Vec<(i32, i32, i16)> = sqlx::query_as(
        "SELECT c.cell_q, c.cell_r, b.building_type_id::smallint FROM buildings.building_cells c
         JOIN buildings.buildings_base b ON b.id = c.building_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(cells.into_iter().map(|(q, r, kind)| (GridCell { q, r }, kind)).collect())
}
