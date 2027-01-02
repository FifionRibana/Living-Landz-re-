//! The teams that mark out a parcel. Only the number of posts set and the time of the next one are
//! kept: the walk is always the same, and is computed again.

use shared::TerrainChunkId;
use shared::grid::GridCell;
use shared::protocol::survey::Report;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Row};

#[derive(Debug, Clone)]
pub struct Survey {
    pub id: i64,
    pub domain: u64,
    pub lord: u64,
    pub player: u64,
    /// The parcel, by its seed: it never goes to the client.
    pub seed: GridCell,
    pub surveyor: Option<u64>,
    pub packed: f64,
    pub food: f64,
    pub posts: usize,
    /// In seconds since 1970.
    pub next_at: f64,
    pub started_at: f64,
}

/// Someone away, and where they are at the moment.
#[derive(Debug, Clone)]
pub struct Member {
    pub id: u64,
    pub cell: GridCell,
    pub chunk: TerrainChunkId,
    /// Where they come back to.
    pub from: GridCell,
    pub from_chunk: TerrainChunkId,
}

const OPEN: &str = "
    SELECT s.id, s.organization_id, s.seed_q, s.seed_r, s.surveyor_id, s.packed, s.food, s.posts,
           extract(epoch FROM s.next_at)::float8 AS next_at, extract(epoch FROM s.started_at)::float8 AS started_at,
           l.id AS lord, l.player_id
    FROM organizations.surveys s JOIN organizations.organizations o ON o.id = s.organization_id
    JOIN units.units l ON l.id = o.leader_unit_id AND l.player_id IS NOT NULL
    WHERE s.outcome IS NULL";

/// The one that a domain has sent, if it is not back. Locked until the end of the transaction.
pub async fn open_survey(db: &mut PgConnection, domain: u64) -> Result<Option<Survey>, sqlx::Error> {
    let row = sqlx::query(&format!("{OPEN} AND s.organization_id = $1 FOR UPDATE OF s"))
        .bind(domain as i64)
        .fetch_optional(db)
        .await?;
    Ok(row.map(|row| Survey {
        id: row.get("id"),
        domain,
        lord: row.get::<i64, _>("lord") as u64,
        player: row.get::<i64, _>("player_id") as u64,
        seed: GridCell { q: row.get("seed_q"), r: row.get("seed_r") },
        surveyor: row.get::<Option<i64>, _>("surveyor_id").map(|id| id as u64),
        packed: row.get("packed"),
        food: row.get("food"),
        posts: row.get::<i16, _>("posts") as usize,
        next_at: row.get("next_at"),
        started_at: row.get("started_at"),
    }))
}

/// The domains whose team has a post to set by now, and the lords to hold first.
pub async fn due_surveys(pool: &PgPool) -> Result<Vec<(u64, u64)>, sqlx::Error> {
    let due: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT s.organization_id, o.leader_unit_id FROM organizations.surveys s
         JOIN organizations.organizations o ON o.id = s.organization_id
         WHERE s.outcome IS NULL AND s.next_at <= now() AND o.leader_unit_id IS NOT NULL
         ORDER BY s.next_at, s.id",
    )
    .fetch_all(pool)
    .await?;
    Ok(due.into_iter().map(|(domain, lord)| (domain as u64, lord as u64)).collect())
}

pub async fn survey_members(db: &mut PgConnection, survey: i64) -> Result<Vec<Member>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT m.*, u.current_cell_q, u.current_cell_r, u.current_chunk_x, u.current_chunk_y
         FROM organizations.survey_members m JOIN units.units u ON u.id = m.unit_id
         WHERE m.survey_id = $1 AND u.current_cell_q IS NOT NULL ORDER BY m.unit_id",
    )
    .bind(survey)
    .fetch_all(db)
    .await?;
    let member = |row: &PgRow| Member {
        id: row.get::<i64, _>("unit_id") as u64,
        cell: GridCell { q: row.get("current_cell_q"), r: row.get("current_cell_r") },
        chunk: TerrainChunkId { x: row.get("current_chunk_x"), y: row.get("current_chunk_y") },
        from: GridCell { q: row.get("from_q"), r: row.get("from_r") },
        from_chunk: TerrainChunkId { x: row.get("from_x"), y: row.get("from_y") },
    };
    Ok(rows.iter().map(member).collect())
}

/// A team leaves, from the cells where its people are. Nobody keeps a place there.
pub async fn start_survey(
    db: &mut PgConnection,
    domain: u64,
    seed: GridCell,
    surveyor: u64,
    people: &[u64],
    packed: f64,
    first_in: f64,
) -> Result<i64, sqlx::Error> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO organizations.surveys (organization_id, seed_q, seed_r, surveyor_id, packed, food, next_at)
         VALUES ($1, $2, $3, $4, $5, $5, now() + interval '1 second' * $6) RETURNING id",
    )
    .bind(domain as i64)
    .bind(seed.q)
    .bind(seed.r)
    .bind(surveyor as i64)
    .bind(packed)
    .bind(first_in)
    .fetch_one(&mut *db)
    .await?;
    let ids: Vec<i64> = people.iter().map(|id| *id as i64).collect();
    sqlx::query(
        "INSERT INTO organizations.survey_members (unit_id, survey_id, from_q, from_r, from_x, from_y, slot_type, slot_index)
         SELECT id, $2, current_cell_q, current_cell_r, current_chunk_x, current_chunk_y, slot_type, slot_index
         FROM units.units WHERE id = ANY($1)",
    )
    .bind(&ids)
    .bind(id)
    .execute(&mut *db)
    .await?;
    sqlx::query("UPDATE units.units SET slot_type = NULL, slot_index = NULL WHERE id = ANY($1)")
        .bind(&ids)
        .execute(db)
        .await?;
    Ok(id)
}

pub async fn move_team(
    db: &mut PgConnection,
    survey: i64,
    cell: GridCell,
    chunk: TerrainChunkId,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE units.units SET current_cell_q = $2, current_cell_r = $3, current_chunk_x = $4, current_chunk_y = $5
         WHERE id IN (SELECT unit_id FROM organizations.survey_members WHERE survey_id = $1)",
    )
    .bind(survey)
    .bind(cell.q)
    .bind(cell.r)
    .bind(chunk.x)
    .bind(chunk.y)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn save_step(
    db: &mut PgConnection,
    survey: i64,
    surveyor: u64,
    posts: usize,
    next_at: f64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE organizations.surveys SET surveyor_id = $2, posts = $3, next_at = to_timestamp($4) WHERE id = $1",
    )
    .bind(survey)
    .bind(surveyor as i64)
    .bind(posts as i16)
    .bind(next_at)
    .execute(db)
    .await?;
    Ok(())
}

/// Everyone goes back to where they were, and to their place there if nobody took it. The player
/// has a report to read. Gives those who have their place again.
pub async fn close_survey(
    db: &mut PgConnection,
    survey: i64,
    report: &Report,
) -> Result<Vec<(u64, String, i32)>, sqlx::Error> {
    let outcome = match report {
        Report::Done { .. } => "done",
        Report::Taken { .. } => "taken",
        Report::Recalled => "recalled",
        Report::Lost => "lost",
    };
    let back: Vec<(i64, Option<String>, Option<i32>)> = sqlx::query_as(
        "UPDATE units.units u SET current_cell_q = m.from_q, current_cell_r = m.from_r,
             current_chunk_x = m.from_x, current_chunk_y = m.from_y,
             slot_type = CASE WHEN m.free THEN m.slot_type END, slot_index = CASE WHEN m.free THEN m.slot_index END
         FROM (SELECT m.*, NOT EXISTS (SELECT FROM units.units o
                   WHERE o.current_cell_q = m.from_q AND o.current_cell_r = m.from_r
                     AND o.slot_type = m.slot_type AND o.slot_index = m.slot_index) AS free
               FROM organizations.survey_members m WHERE m.survey_id = $1) m
         WHERE u.id = m.unit_id RETURNING u.id, u.slot_type, u.slot_index",
    )
    .bind(survey)
    .fetch_all(&mut *db)
    .await?;
    sqlx::query("DELETE FROM organizations.survey_members WHERE survey_id = $1").bind(survey).execute(&mut *db).await?;
    sqlx::query("UPDATE organizations.surveys SET outcome = $2, ended_at = now(), report = $3 WHERE id = $1")
        .bind(survey)
        .bind(outcome)
        .bind(sqlx::types::Json(report))
        .execute(db)
        .await?;
    Ok(back.into_iter().filter_map(|(id, kind, index)| Some((id as u64, kind?, index?))).collect())
}

pub async fn unread_report(db: &mut PgConnection, domain: u64) -> Result<Option<Report>, sqlx::Error> {
    let report: Option<sqlx::types::Json<Report>> = sqlx::query_scalar(
        "SELECT report FROM organizations.surveys WHERE organization_id = $1 AND report IS NOT NULL
         ORDER BY ended_at DESC LIMIT 1",
    )
    .bind(domain as i64)
    .fetch_optional(db)
    .await?;
    Ok(report.map(|report| report.0))
}

/// The name of one of these people who is away with a team.
pub async fn who_surveys(pool: &PgPool, ids: &[u64]) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT u.first_name FROM organizations.survey_members m JOIN units.units u ON u.id = m.unit_id
         WHERE m.unit_id = ANY($1) LIMIT 1",
    )
    .bind(ids.iter().map(|id| *id as i64).collect::<Vec<_>>())
    .fetch_optional(pool)
    .await
}

/// The team of these people sets no post before a time. Gives whether there was one.
pub async fn hold_up_survey(pool: &PgPool, people: &[u64], until: u64) -> Result<bool, sqlx::Error> {
    let held = sqlx::query(
        "UPDATE organizations.surveys SET next_at = greatest(next_at, to_timestamp($2))
         WHERE outcome IS NULL AND id IN (SELECT survey_id FROM organizations.survey_members WHERE unit_id = ANY($1))",
    )
    .bind(people.iter().map(|id| *id as i64).collect::<Vec<_>>())
    .bind(until as f64)
    .execute(pool)
    .await?;
    Ok(held.rows_affected() > 0)
}
