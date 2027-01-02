//! The parcels that the domains hold, and how well they are kept.

use shared::grid::GridCell;
use shared::territory::{Keep, is_contestable};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};

#[derive(Debug, Clone)]
pub struct Held {
    pub domain: i64,
    /// It never goes to a client.
    pub seed: GridCell,
    pub home: bool,
    pub steps: i32,
    /// As it was when it was written: see `pass`.
    pub keep: Keep,
}

impl Held {
    /// Brings its state to a later time. The first one never goes bad.
    pub fn pass(&mut self, now: f64, week: f64) {
        if !self.home {
            self.keep.pass(now, week);
        }
    }

    /// A neighbour may mark it out.
    pub fn is_contestable(&self) -> bool {
        !self.home && is_contestable(self.keep.condition)
    }
}

const HELD: &str = "
    SELECT organization_id, seed_q, seed_r, home, steps, condition::float8 AS condition,
           extract(epoch FROM seen_at)::float8 AS seen_at, extract(epoch FROM kept_until)::float8 AS kept_until
    FROM organizations.parcels";

fn held(row: &PgRow) -> Held {
    Held {
        domain: row.get("organization_id"),
        seed: GridCell { q: row.get("seed_q"), r: row.get("seed_r") },
        home: row.get("home"),
        steps: row.get::<i16, _>("steps").into(),
        keep: Keep { condition: row.get("condition"), at: row.get("seen_at"), until: row.get("kept_until") },
    }
}

/// Those of a domain, from the first one outwards. Locked until the end of the transaction.
pub async fn parcels_of(db: &mut PgConnection, domain: u64) -> Result<Vec<Held>, sqlx::Error> {
    let order = "ORDER BY NOT home, steps, seed_q, seed_r FOR UPDATE";
    let query = format!("{HELD} WHERE organization_id = $1 {order}");
    Ok(sqlx::query(&query).bind(domain as i64).fetch_all(db).await?.iter().map(held).collect())
}

/// Those of these parcels that have a master.
pub async fn parcels_at(db: &mut PgConnection, seeds: &[GridCell]) -> Result<Vec<Held>, sqlx::Error> {
    let (q, r): (Vec<i32>, Vec<i32>) = seeds.iter().map(|seed| (seed.q, seed.r)).unzip();
    let order = "ORDER BY seed_q, seed_r FOR UPDATE";
    let query = format!("{HELD} WHERE (seed_q, seed_r) IN (SELECT * FROM unnest($1::int[], $2::int[])) {order}");
    Ok(sqlx::query(&query).bind(q).bind(r).fetch_all(db).await?.iter().map(held).collect())
}

pub async fn save_keep(db: &mut PgConnection, parcel: &Held) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE organizations.parcels SET condition = $3, seen_at = to_timestamp($4), kept_until = to_timestamp($5)
         WHERE seed_q = $1 AND seed_r = $2",
    )
    .bind(parcel.seed.q)
    .bind(parcel.seed.r)
    .bind(parcel.keep.condition as f32)
    .bind(parcel.keep.at)
    .bind(parcel.keep.until)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn save_steps(db: &mut PgConnection, seed: GridCell, steps: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE organizations.parcels SET steps = $3 WHERE seed_q = $1 AND seed_r = $2")
        .bind(seed.q)
        .bind(seed.r)
        .bind(steps as i16)
        .execute(db)
        .await?;
    Ok(())
}

/// A domain loses a parcel, and the cells that it has there.
pub async fn lose_parcel(
    db: &mut PgConnection,
    domain: i64,
    seed: GridCell,
    cells: &[GridCell],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM organizations.parcels WHERE organization_id = $1 AND seed_q = $2 AND seed_r = $3")
        .bind(domain)
        .bind(seed.q)
        .bind(seed.r)
        .execute(&mut *db)
        .await?;
    let (q, r): (Vec<i32>, Vec<i32>) = cells.iter().map(|cell| (cell.q, cell.r)).unzip();
    sqlx::query(
        "DELETE FROM organizations.territory_cells WHERE organization_id = $1
         AND (cell_q, cell_r) IN (SELECT * FROM unnest($2::int[], $3::int[]))",
    )
    .bind(domain)
    .bind(q)
    .bind(r)
    .execute(db)
    .await?;
    Ok(())
}
