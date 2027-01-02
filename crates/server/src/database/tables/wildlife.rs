//! The wild animals: `wildlife.populations`, a row for each species of a zone, and
//! `wildlife.herds`, whose animals are already counted in the zone of their den.

use std::collections::{HashMap, HashSet};

use shared::grid::GridCell;
use shared::ProfessionEnum;
use shared::wildlife::{
    ABSENT_DAYS, Eye, Flock, FlockView, Folk, Herd, Mood, ORDINARY_EYE, Raid, Species, WILDLIFE, Zone,
};
use shared::{ActionTypeEnum, BuildingTypeEnum};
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

/// Whether `u` holds a torch.
const TORCH: &str = "EXISTS (SELECT FROM units.unit_equipment e
    JOIN resources.item_instances x ON x.id = e.item_instance_id JOIN resources.items i ON i.id = x.item_id
    WHERE e.unit_id = u.id AND i.slug = 'torch')";

/// Where people are, and how many. Children and the dead have no cell.
pub async fn all_folk(pool: &PgPool) -> Result<Vec<Folk>, sqlx::Error> {
    let cells: Vec<(i32, i32, i64, bool)> = sqlx::query_as(&format!(
        "SELECT current_cell_q, current_cell_r, count(*), bool_or({TORCH}) FROM units.units u
         WHERE current_cell_q IS NOT NULL AND current_cell_r IS NOT NULL GROUP BY 1, 2",
    ))
    .fetch_all(pool)
    .await?;
    Ok(cells
        .into_iter()
        .map(|(q, r, count, torch)| Folk { cell: GridCell { q, r }, count: count as u32, torch })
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

/// Gives their animals to the buildings that stand and have none yet, then reads all the flocks,
/// each with its building and its player. `here`: the players who are connected.
pub async fn load_flocks(pool: &PgPool, here: &[u64]) -> Result<Vec<(u64, Option<u64>, FlockView)>, sqlx::Error> {
    let kinds = [BuildingTypeEnum::Bergerie, BuildingTypeEnum::Poulailler, BuildingTypeEnum::Rucher];
    let full = kinds.map(|kind| Flock::of(kind).map_or(0, Flock::full) as i16);
    sqlx::query(
        "INSERT INTO wildlife.livestock (building_id, count)
         SELECT b.id, k.count FROM buildings.buildings_base b
         JOIN unnest($1::int[], $2::smallint[]) AS k (kind, count) ON k.kind = b.building_type_id
         WHERE b.is_built ON CONFLICT DO NOTHING",
    )
    .bind(kinds.map(|kind| i32::from(kind.to_id())).to_vec())
    .bind(full.to_vec())
    .execute(pool)
    .await?;
    let rows = sqlx::query(
        "SELECT b.id, b.building_type_id::smallint AS kind, b.cell_q, b.cell_r, l.count, l.fenced, l.indoors,
                lord.player_id, p.last_login_at < now() - make_interval(days => $2) AS away,
                EXISTS (SELECT FROM units.units u WHERE u.current_cell_q = b.cell_q AND u.current_cell_r = b.cell_r
                    AND (u.id = o.leader_unit_id OR EXISTS (
                        SELECT FROM organizations.members m WHERE m.organization_id = o.id AND m.unit_id = u.id)))
                    AS shepherd,
                raid.species_id, raid.guard, raid.taken, extract(epoch FROM raid.at)::float8 AS at
         FROM wildlife.livestock l JOIN buildings.buildings_base b ON b.id = l.building_id
         LEFT JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
         LEFT JOIN organizations.organizations o ON o.id = t.organization_id
         LEFT JOIN units.units lord ON lord.id = o.leader_unit_id
         LEFT JOIN game.players p ON p.id = lord.player_id AND NOT p.id = ANY($1)
         LEFT JOIN LATERAL (SELECT * FROM wildlife.raids r WHERE r.building_id = b.id
             AND r.at > now() - make_interval(days => $2) ORDER BY r.night DESC LIMIT 1) raid ON true
         ORDER BY b.id",
    )
    .bind(here.iter().map(|id| *id as i64).collect::<Vec<_>>())
    .bind(ABSENT_DAYS as i32)
    .fetch_all(pool)
    .await?;
    let mut flocks = Vec::new();
    for row in rows {
        let Some(kind) = BuildingTypeEnum::from_id(row.try_get("kind")?).and_then(Flock::of) else { continue };
        let raid = match row.try_get::<Option<i16>, _>("species_id")? {
            Some(species) => Some(Raid {
                species,
                guard: row.try_get("guard")?,
                taken: row.try_get::<i16, _>("taken")? as u16,
                at: row.try_get("at")?,
            }),
            None => None,
        };
        let view = FlockView {
            cell: GridCell { q: row.try_get("cell_q")?, r: row.try_get("cell_r")? },
            kind,
            count: row.try_get::<i16, _>("count")? as u16,
            fenced: row.try_get("fenced")?,
            shepherd: row.try_get("shepherd")?,
            indoors: row.try_get("indoors")?,
            alone: row.try_get::<Option<bool>, _>("away")?.unwrap_or(false),
            raid,
        };
        let player: Option<i64> = row.try_get("player_id")?;
        flocks.push((row.try_get::<i64, _>("id")? as u64, player.map(|id| id as u64), view));
    }
    Ok(flocks)
}

/// An attack on the flock of a building: one row for its night.
pub async fn save_raid(pool: &PgPool, building: u64, raid: &Raid) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE wildlife.livestock SET count = greatest(count - $2, 0) WHERE building_id = $1")
        .bind(building as i64)
        .bind(raid.taken as i16)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO wildlife.raids AS r (building_id, night, species_id, guard, taken, at)
         SELECT building_id, date '1970-01-01' + $2, $3, $4, $5, to_timestamp($6)
         FROM wildlife.livestock WHERE building_id = $1
         ON CONFLICT (building_id, night) DO UPDATE SET species_id = EXCLUDED.species_id,
             guard = EXCLUDED.guard, taken = r.taken + EXCLUDED.taken, at = EXCLUDED.at",
    )
    .bind(building as i64)
    .bind(raid.night() as i32)
    .bind(raid.species)
    .bind(raid.guard)
    .bind(raid.taken as i16)
    .bind(raid.at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Someone away from the houses, whom wild animals may meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outsider {
    pub id: u64,
    pub player: u64,
    pub cell: GridCell,
    /// They hold one.
    pub torch: bool,
}

/// The people of the domains who are on a cell without a building, or at work in a field. Those
/// who rest are at home, as those whom a wound keeps in bed; those who travel or fight are not there.
pub async fn outsiders(pool: &PgPool) -> Result<Vec<Outsider>, sqlx::Error> {
    let rows: Vec<(i64, i64, i32, i32, bool)> = sqlx::query_as(&format!(
        "WITH theirs AS (
             SELECT id AS unit_id, player_id FROM units.units WHERE is_lord AND player_id IS NOT NULL
             UNION SELECT m.unit_id, l.player_id FROM organizations.members m
             JOIN organizations.organizations o ON o.id = m.organization_id AND o.organization_type_id BETWEEN 1 AND 19
             JOIN units.units l ON l.id = o.leader_unit_id WHERE l.player_id IS NOT NULL)
         SELECT u.id, t.player_id, at.q, at.r, {TORCH} FROM theirs t JOIN units.units u ON u.id = t.unit_id
         LEFT JOIN units.unit_derived_stats d ON d.unit_id = u.id
         LEFT JOIN actions.scheduled_actions a
             ON a.id = u.working_on_action_id AND a.status_id IN (1, 2) AND a.action_type_id = $1
         LEFT JOIN actions.farm_actions f ON f.action_id = a.id
         CROSS JOIN LATERAL (SELECT coalesce(f.cell_q, u.current_cell_q) AS q,
             coalesce(f.cell_r, u.current_cell_r) AS r) at
         WHERE at.q IS NOT NULL AND at.r IS NOT NULL AND d.resting IS NOT TRUE
           AND NOT EXISTS (SELECT FROM buildings.buildings_base b WHERE b.cell_q = at.q AND b.cell_r = at.r)
           AND NOT EXISTS (SELECT FROM combat.wounds w
               WHERE w.unit_id = u.id AND w.severity = 'severe' AND w.heals_at > now())
           AND NOT EXISTS (SELECT FROM combat.fighters f WHERE f.unit_id = u.id AND f.outcome IS NULL)
           AND NOT EXISTS (SELECT FROM actions.move_unit_actions m JOIN actions.scheduled_actions s
               ON s.id = m.action_id WHERE m.unit_id = u.id AND s.status_id IN (1, 2))
         ORDER BY u.id",
    ))
    .bind(ActionTypeEnum::Farm.to_id())
    .fetch_all(pool)
    .await?;
    let read = |(id, player, q, r, torch): (i64, i64, i32, i32, bool)| Outsider {
        id: id as u64,
        player: player as u64,
        cell: GridCell { q, r },
        torch,
    };
    Ok(rows.into_iter().map(read).collect())
}
