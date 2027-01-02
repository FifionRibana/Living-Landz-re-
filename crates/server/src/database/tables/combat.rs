//! The fights, `combat.*`: written at the end of each turn, so that they go on after a stop.

use serde::Serialize;
use serde::de::DeserializeOwned;
use shared::EquipmentSlotEnum;
use shared::combat::{COMBAT, Event, Severity};
use shared::grid::GridCell;
use shared::protocol::combat::Stance;
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};

/// A wound not healed yet.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Wound {
    pub unit_id: i64,
    pub severity: Severity,
    /// The part of the life still missing.
    pub lost: f64,
    pub cause: String,
    pub heals_in: f64,
    pub healer: Option<String>,
}

pub async fn load_wounds(db: &mut PgConnection, ids: &[i64]) -> Result<Vec<Wound>, sqlx::Error> {
    sqlx::query_as(
        "SELECT w.unit_id, w.severity, w.cause, h.first_name AS healer,
                extract(epoch FROM w.heals_at - now())::float8 AS heals_in,
                w.lost * (extract(epoch FROM w.heals_at - now()) / extract(epoch FROM w.heals_at - w.got_at))::float8
                    AS lost
         FROM combat.wounds w LEFT JOIN units.units h ON h.id = w.healed_by
         WHERE w.unit_id = ANY($1) AND w.heals_at > now()",
    )
    .bind(ids)
    .fetch_all(db)
    .await
}

/// A new wound, in place of the one they had. `seconds`: until it is healed.
pub async fn wound(
    db: &mut PgConnection,
    unit: u64,
    severity: Severity,
    lost: f64,
    cause: &str,
    seconds: f64,
    healer: Option<u64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE combat.wounds SET heals_at = greatest(now(), got_at + interval '1 second')
         WHERE unit_id = $1 AND heals_at > now()",
    )
    .bind(unit as i64)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO combat.wounds (unit_id, severity, lost, cause, heals_at, healed_by)
         VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5), $6)",
    )
    .bind(unit as i64)
    .bind(severity)
    .bind(lost)
    .bind(cause)
    .bind(seconds.max(1.0))
    .bind(healer.map(|id| id as i64))
    .execute(db)
    .await?;
    Ok(())
}

/// What each one wears or holds: the object, what it is, its quality and its condition.
#[derive(Debug, Clone, Copy, sqlx::FromRow)]
pub struct Gear {
    pub unit_id: i64,
    pub slot: i16,
    pub id: i64,
    pub item: i32,
    pub quality: f32,
    pub condition: f32,
    /// Made to fight: its blows wear it.
    pub is_weapon: bool,
}

pub async fn load_gear(db: &mut PgConnection, ids: &[i64]) -> Result<Vec<Gear>, sqlx::Error> {
    sqlx::query_as(
        "SELECT e.unit_id, e.equipment_slot_id::smallint AS slot, x.id, x.item_id AS item, x.quality, x.condition,
                i.wear_class IS NOT DISTINCT FROM 'weapon' AS is_weapon
         FROM units.unit_equipment e JOIN resources.item_instances x ON x.id = e.item_instance_id
             JOIN resources.items i ON i.id = x.item_id
         WHERE e.unit_id = ANY($1) ORDER BY e.unit_id, e.equipment_slot_id",
    )
    .bind(ids)
    .fetch_all(db)
    .await
}

impl Gear {
    pub fn is_shield(&self) -> bool {
        self.slot == EquipmentSlotEnum::OffHand.to_id() && self.item == COMBAT.shield.item_id
    }
}

pub async fn load_stances(db: &mut PgConnection, ids: &[i64]) -> Result<Vec<(u64, Stance)>, sqlx::Error> {
    let rows: Vec<(i64, _, _)> =
        sqlx::query_as("SELECT unit_id, posture, reaction FROM combat.stances WHERE unit_id = ANY($1)")
            .bind(ids)
            .fetch_all(db)
            .await?;
    Ok(rows.into_iter().map(|(id, posture, reaction)| (id as u64, Stance { posture, reaction })).collect())
}

pub async fn save_stance(pool: &PgPool, unit: u64, stance: Stance) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO combat.stances (unit_id, posture, reaction) VALUES ($1, $2, $3)
         ON CONFLICT (unit_id) DO UPDATE SET posture = EXCLUDED.posture, reaction = EXCLUDED.reaction",
    )
    .bind(unit as i64)
    .bind(stance.posture)
    .bind(stance.reaction)
    .execute(pool)
    .await?;
    Ok(())
}

/// The name of one of these people who is in a fight.
pub async fn who_fights(pool: &PgPool, ids: &[u64]) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT u.first_name FROM combat.fighters f JOIN units.units u ON u.id = f.unit_id
         WHERE f.unit_id = ANY($1) AND f.outcome IS NULL LIMIT 1",
    )
    .bind(ids.iter().map(|id| *id as i64).collect::<Vec<_>>())
    .fetch_optional(pool)
    .await
}

/// Whether someone is on their way from one cell to another.
pub async fn travels(db: &mut PgConnection, unit: u64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM actions.move_unit_actions m JOIN actions.scheduled_actions s ON s.id = m.action_id
                        WHERE m.unit_id = $1 AND s.status_id IN (1, 2))",
    )
    .bind(unit as i64)
    .fetch_one(db)
    .await
}

/// The name of the domain that a lord leads.
pub async fn domain_of(db: &mut PgConnection, lord: u64) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM organizations.organizations WHERE leader_unit_id = $1 ORDER BY id LIMIT 1")
        .bind(lord as i64)
        .fetch_optional(db)
        .await
}

/// Opens a fight, if none of these people is in another one. `people`: with their side. A `rival`
/// makes it a duel.
pub async fn open_fight(
    pool: &PgPool,
    player: u64,
    rival: Option<u64>,
    seed: i64,
    cell: GridCell,
    people: &[(u64, u8)],
    state: &impl Serialize,
) -> Result<i64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO combat.fights (kind, player_id, seed, cell_q, cell_r, state, rival_id)
         VALUES ($6, $1, $2, $3, $4, $5::jsonb, $7) RETURNING id",
    )
    .bind(player as i64)
    .bind(seed)
    .bind(cell.q)
    .bind(cell.r)
    .bind(text(state)?)
    .bind(if rival.is_some() { "duel" } else { "beast" })
    .bind(rival.map(|id| id as i64))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO combat.fighters (fight_id, unit_id, side) SELECT $1, unnest($2::bigint[]), unnest($3::smallint[])")
        .bind(id)
        .bind(people.iter().map(|(id, _)| *id as i64).collect::<Vec<_>>())
        .bind(people.iter().map(|(_, side)| i16::from(*side)).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// A turn is over: what happened in it, and where the fight stands.
pub async fn save_turn(
    pool: &PgPool,
    fight: i64,
    turn: u32,
    orders: &impl Serialize,
    events: &[Event],
    state: &impl Serialize,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO combat.turns (fight_id, turn, orders, events) VALUES ($1, $2, $3::jsonb, $4::jsonb)
         ON CONFLICT DO NOTHING",
    )
    .bind(fight)
    .bind(turn as i32)
    .bind(text(orders)?)
    .bind(text(&events)?)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE combat.fights SET turn = $2, state = $3::jsonb WHERE id = $1 AND ended_at IS NULL")
        .bind(fight)
        .bind(turn as i32)
        .bind(text(state)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// The fight is over. `outcomes`: of each person still there; the others are free too. `told`: whether
/// the player read it, then their rival. To be called with all that it changes.
pub async fn close_fight(
    db: &mut PgConnection,
    fight: i64,
    outcomes: &[(u64, &str)],
    report: &[String],
    told: [bool; 2],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE combat.fighters f SET outcome = t.outcome FROM unnest($2::bigint[], $3::text[]) AS t (id, outcome)
         WHERE f.fight_id = $1 AND f.unit_id = t.id",
    )
    .bind(fight)
    .bind(outcomes.iter().map(|(id, _)| *id as i64).collect::<Vec<_>>())
    .bind(outcomes.iter().map(|(_, outcome)| *outcome).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    sqlx::query("UPDATE combat.fighters SET outcome = 'stopped' WHERE fight_id = $1 AND outcome IS NULL")
        .bind(fight)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "UPDATE combat.fights SET state = NULL, result = $2::jsonb, told = $3, rival_told = $4, ended_at = now() WHERE id = $1",
    )
    .bind(fight)
    .bind(text(&report)?)
    .bind(told[0])
    .bind(told[1])
    .execute(db)
    .await?;
    Ok(())
}

/// A fight that cannot go on: everyone is free again, and nobody is hurt.
pub async fn stop_fight(pool: &PgPool, fight: i64) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    close_fight(&mut tx, fight, &[], &[], [true; 2]).await?;
    tx.commit().await
}

/// The fights that a stop of the server cut short. Nothing in place of a state that this server
/// cannot read.
pub async fn running_fights<S: DeserializeOwned>(pool: &PgPool) -> Result<Vec<(i64, Option<S>)>, sqlx::Error> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, state::text FROM combat.fights WHERE ended_at IS NULL ORDER BY id")
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(id, state)| (id, serde_json::from_str(&state).ok())).collect())
}

/// What happened while the player was away, told once.
pub async fn untold_fights(pool: &PgPool, player: u64) -> Result<Vec<Vec<String>>, sqlx::Error> {
    let rows: Vec<(i64, Json<Vec<String>>)> = sqlx::query_as(
        "UPDATE combat.fights SET told = told OR player_id = $1, rival_told = rival_told OR rival_id = $1
         WHERE ended_at IS NOT NULL AND (player_id = $1 AND NOT told OR rival_id = $1 AND NOT rival_told)
         RETURNING id, result",
    )
    .bind(player as i64)
    .fetch_all(pool)
    .await?;
    let mut rows = rows;
    rows.sort_by_key(|(id, _)| *id);
    Ok(rows.into_iter().map(|(_, report)| report.0).collect())
}

fn text(value: &impl Serialize) -> Result<String, sqlx::Error> {
    serde_json::to_string(value).map_err(|e| sqlx::Error::Encode(e.into()))
}
