//! The groups that people fight in, `combat.groups`, and the ground where they do.

use std::collections::HashMap;

use shared::grid::GridCell;
use shared::protocol::combat::Troop;
use shared::{BiomeTypeEnum, BuildingTypeEnum};
use sqlx::{PgConnection, PgPool};

/// The groups of a player. Those who died or left the domain are no longer in them.
pub async fn load_troops(pool: &PgPool, player: u64, domain: &[u64]) -> Result<Vec<Troop>, sqlx::Error> {
    let rows: Vec<(i64, Option<i64>, Vec<i64>)> = sqlx::query_as(
        "SELECT g.id, g.officer_id, array_agg(m.unit_id ORDER BY m.unit_id)
         FROM combat.groups g JOIN combat.group_members m ON m.group_id = g.id
         WHERE g.player_id = $1 AND m.unit_id = ANY($2) GROUP BY g.id ORDER BY g.id",
    )
    .bind(player as i64)
    .bind(ids(domain))
    .fetch_all(pool)
    .await?;
    let read = |(id, officer, members): (i64, Option<i64>, Vec<i64>)| Troop {
        id: id as u64,
        officer: officer.filter(|one| members.contains(one)).map(|one| one as u64),
        members: members.into_iter().map(|one| one as u64).collect(),
    };
    Ok(rows.into_iter().map(read).collect())
}

/// Makes a group of these people, who leave the one they were in. Without anyone it is no more.
pub async fn save_troop(
    pool: &PgPool,
    player: u64,
    group: Option<u64>,
    officer: Option<u64>,
    members: &[u64],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let officer = officer.map(|one| one as i64);
    let id: Option<i64> = match group {
        None if members.is_empty() => None,
        None => {
            sqlx::query_scalar("INSERT INTO combat.groups (player_id, officer_id) VALUES ($1, $2) RETURNING id")
                .bind(player as i64)
                .bind(officer)
                .fetch_optional(&mut *tx)
                .await?
        }
        Some(group) => {
            sqlx::query_scalar("UPDATE combat.groups SET officer_id = $3 WHERE id = $1 AND player_id = $2 RETURNING id")
                .bind(group as i64)
                .bind(player as i64)
                .bind(officer)
                .fetch_optional(&mut *tx)
                .await?
        }
    };
    // That of someone else, or of nobody.
    let Some(id) = id else { return Ok(()) };
    sqlx::query("DELETE FROM combat.group_members WHERE group_id = $1 AND unit_id <> ALL($2)")
        .bind(id)
        .bind(ids(members))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO combat.group_members (unit_id, group_id) SELECT unnest($2::bigint[]), $1
         ON CONFLICT (unit_id) DO UPDATE SET group_id = EXCLUDED.group_id",
    )
    .bind(id)
    .bind(ids(members))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM combat.groups g WHERE g.player_id = $1
         AND NOT EXISTS (SELECT FROM combat.group_members m WHERE m.group_id = g.id)",
    )
    .bind(player as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Where these people are, without those who are on their way, with a
/// survey team or in a fight.
pub async fn standing_at(db: &mut PgConnection, people: &[u64]) -> Result<HashMap<u64, GridCell>, sqlx::Error> {
    let rows: Vec<(i64, i32, i32)> = sqlx::query_as(
        "SELECT u.id, u.current_cell_q, u.current_cell_r FROM units.units u
         WHERE u.id = ANY($1) AND u.current_cell_q IS NOT NULL AND u.current_cell_r IS NOT NULL
           AND NOT EXISTS (SELECT FROM combat.fighters f WHERE f.unit_id = u.id AND f.outcome IS NULL)
           AND NOT EXISTS (SELECT FROM organizations.survey_members t WHERE t.unit_id = u.id)
           AND NOT EXISTS (SELECT FROM actions.move_unit_actions m JOIN actions.scheduled_actions s
               ON s.id = m.action_id WHERE m.unit_id = u.id AND s.status_id IN (1, 2))",
    )
    .bind(ids(people))
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(id, q, r)| (id as u64, GridCell { q, r })).collect())
}

/// What covers each cell at so many steps around one, as `combat.json` names it. Nothing is said of
/// the meadow.
pub async fn ground_around(
    db: &mut PgConnection,
    centre: GridCell,
    reach: i32,
) -> Result<HashMap<GridCell, String>, sqlx::Error> {
    let cells: Vec<(i32, i32, i16, bool, Option<i32>, bool)> = sqlx::query_as(
        "SELECT c.q, c.r, c.biome_id, coalesce(c.tree_density, 0) >= 0.5,
                (SELECT b.building_type_id FROM buildings.buildings_base b
                 WHERE b.is_built AND (b.cell_q = c.q AND b.cell_r = c.r OR EXISTS (
                     SELECT FROM buildings.building_cells p
                     WHERE p.building_id = b.id AND p.cell_q = c.q AND p.cell_r = c.r)) LIMIT 1),
                EXISTS (SELECT FROM farming.fields f WHERE f.cell_q = c.q AND f.cell_r = c.r)
         FROM terrain.cells c WHERE c.q BETWEEN $1 - $3 AND $1 + $3 AND c.r BETWEEN $2 - $3 AND $2 + $3",
    )
    .bind(centre.q)
    .bind(centre.r)
    .bind(reach)
    .fetch_all(&mut *db)
    .await?;
    // A street goes further than the cells where it begins and ends.
    let paths: Vec<Option<Vec<u8>>> = sqlx::query_scalar(
        "SELECT cell_path FROM terrain.road_segments
         WHERE least(start_q, end_q) <= $1 + 2 * $3 AND greatest(start_q, end_q) >= $1 - 2 * $3
           AND least(start_r, end_r) <= $2 + 2 * $3 AND greatest(start_r, end_r) >= $2 - 2 * $3",
    )
    .bind(centre.q)
    .bind(centre.r)
    .bind(reach)
    .fetch_all(db)
    .await?;
    let path = |bytes: Vec<u8>| -> Option<Vec<(i32, i32)>> {
        Some(bincode::decode_from_slice(&bytes, bincode::config::standard()).ok()?.0)
    };
    let streets: Vec<(i32, i32)> = paths.into_iter().flatten().filter_map(path).flatten().collect();
    let cover = |(q, r, biome, trees, building, field): (i32, i32, i16, bool, Option<i32>, bool)| {
        let biome = BiomeTypeEnum::from_id(biome).unwrap_or(BiomeTypeEnum::Undefined);
        let building = building.and_then(|id| BuildingTypeEnum::from_id(id as i16));
        let slug = match building {
            Some(building) => cover_of(building),
            None if streets.contains(&(q, r)) => "road",
            None if is_water(biome) => "water",
            None if field => "field",
            None if trees => "forest",
            None => return None,
        };
        Some((GridCell { q, r }, slug.to_string()))
    };
    Ok(cells.into_iter().filter_map(cover).collect())
}

fn is_water(biome: BiomeTypeEnum) -> bool {
    use BiomeTypeEnum::*;
    matches!(biome, Ocean | DeepOcean | Lake | River)
}

/// The cover that a building gives. Those that the rules do not name are worth a house.
fn cover_of(building: BuildingTypeEnum) -> &'static str {
    use BuildingTypeEnum::*;
    match building {
        Forge => "forge",
        LieuDeCulte | TempleHospice => "cult",
        TourDeGuet => "watchtower",
        Entrepot | EntrepotComptoir | GrenierSilo => "warehouse",
        Glaciere => "iceHouse",
        Ferme => "farm",
        Ecurie => "stable",
        PlaceMarche => "market",
        PontBois | PontPierre => "road",
        _ => "houses",
    }
}

fn ids(people: &[u64]) -> Vec<i64> {
    people.iter().map(|id| *id as i64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_building_has_a_cover_of_the_rules() {
        for building in BuildingTypeEnum::iter() {
            assert!(shared::combat::COMBAT.cover(cover_of(building)).is_some(), "{building:?}");
        }
    }
}
