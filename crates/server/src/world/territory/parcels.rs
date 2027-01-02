//! The parcels that the land is cut in: a Voronoi diagram computed from the coordinates and a
//! secret number alone. Nothing of it may reach a client before the land is theirs, so neither
//! this code nor the number is in `shared`.

use std::collections::{HashMap, HashSet, VecDeque};

use shared::grid::{GridCell, hex_distance};
use shared::territory::TERRITORY;
use sqlx::{PgConnection, PgPool};

/// One seed per square of a grid, moved by a jitter drawn from the square and the secret: any
/// parcel can be found again from any of its cells, whether the map has been generated or not.
pub struct Parcels {
    secret: u64,
}

impl Parcels {
    pub fn new(secret: u64) -> Self {
        Self { secret }
    }

    /// With the secret of this world, drawn once by the migration.
    pub async fn read(pool: &PgPool) -> Result<Self, String> {
        let secret: i64 = sqlx::query_scalar("SELECT value FROM organizations.parcel_secret")
            .fetch_one(pool)
            .await
            .map_err(|e| format!("No secret for the parcels: {e}"))?;
        Ok(Self::new(secret as u64))
    }

    /// Changing this moves every parcel.
    fn seed_of_square(&self, x: i32, y: i32) -> GridCell {
        let cut = &TERRITORY.parcels;
        let mut h = self.secret ^ ((x as u32 as u64) << 32 | y as u32 as u64);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
        let jitter = |bits: u64| (bits % (2 * cut.jitter as u64 + 1)) as i32 - cut.jitter;
        GridCell { q: x * cut.spacing + jitter(h & 0xffff_ffff), r: y * cut.spacing + jitter(h >> 32) }
    }

    /// The seed of the parcel a cell belongs to, which names it. On a tie, the smallest (q, r) wins.
    pub fn parcel_of(&self, cell: GridCell) -> GridCell {
        let spacing = TERRITORY.parcels.spacing;
        let (x, y) = (cell.q.div_euclid(spacing), cell.r.div_euclid(spacing));
        // The closest seed is less than two squares away.
        (-2..=2)
            .flat_map(|i| (-2..=2).map(move |j| self.seed_of_square(x + i, y + j)))
            .min_by_key(|seed| (hex_distance(cell, *seed), seed.q, seed.r))
            .expect("25 squares")
    }

    /// Every cell of the parcel around a seed.
    pub fn cells_of(&self, seed: GridCell) -> Vec<GridCell> {
        let mut cells = Vec::new();
        let mut seen = HashSet::from([seed]);
        let mut queue = VecDeque::from([seed]);
        while let Some(cell) = queue.pop_front() {
            if self.parcel_of(cell) != seed {
                continue;
            }
            cells.push(cell);
            queue.extend(cell.neighbors().into_iter().filter(|next| seen.insert(*next)));
        }
        cells
    }
}

/// The name of a domain that holds the parcel of this cell, or some of its land. Nobody else can
/// start there: a new domain gets its parcel whole.
pub async fn holder_near(pool: &PgPool, cell: GridCell) -> Result<Option<String>, String> {
    let parcels = Parcels::read(pool).await?;
    let seed = parcels.parcel_of(cell);
    let (q, r): (Vec<i32>, Vec<i32>) = parcels.cells_of(seed).into_iter().map(|cell| (cell.q, cell.r)).unzip();
    sqlx::query_scalar(
        "SELECT name FROM organizations.organizations WHERE id IN (
             SELECT organization_id FROM organizations.parcels WHERE seed_q = $1 AND seed_r = $2
             UNION SELECT organization_id FROM organizations.territory_cells
             WHERE (cell_q, cell_r) IN (SELECT * FROM unnest($3::int[], $4::int[]))) ORDER BY id LIMIT 1",
    )
    .bind(seed.q)
    .bind(seed.r)
    .bind(q)
    .bind(r)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("The land around {cell:?} can't be read: {e}"))
}

/// Gives a new domain the whole parcel of its first cell, or nothing when some of it is taken.
pub async fn claim_home(pool: &PgPool, domain: u64, cell: GridCell) -> Result<Vec<GridCell>, String> {
    let parcels = Parcels::read(pool).await?;
    let seed = parcels.parcel_of(cell);
    let cells = parcels.cells_of(seed);
    let (q, r): (Vec<i32>, Vec<i32>) = cells.iter().map(|cell| (cell.q, cell.r)).unzip();
    let claim = async {
        let mut tx = pool.begin().await?;
        hold_home(&mut tx, domain, seed).await?;
        sqlx::query(
            "INSERT INTO organizations.territory_cells (organization_id, cell_q, cell_r)
             SELECT $1, * FROM unnest($2::int[], $3::int[])",
        )
        .bind(domain as i64)
        .bind(q)
        .bind(r)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    };
    claim.await.map_err(|e: sqlx::Error| format!("The parcel of {cell:?} is not free: {e}"))?;
    Ok(cells)
}

async fn hold_home(db: &mut PgConnection, domain: u64, seed: GridCell) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO organizations.parcels (organization_id, seed_q, seed_r, home) VALUES ($1, $2, $3, true)")
        .bind(domain as i64)
        .bind(seed.q)
        .bind(seed.r)
        .execute(db)
        .await
        .map(|_| ())
}

/// The domains founded before the parcels keep their cells as they are. Each only gets the parcel
/// it starts from: the one of its first building, or the next one where it holds the most cells.
pub async fn give_old_domains_a_home(pool: &PgPool) -> Result<(), String> {
    let parcels = Parcels::read(pool).await?;
    let failed = |e: sqlx::Error| format!("The old domains have no parcel: {e}");
    let homeless: Vec<(i64, Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT id, headquarters_cell_q, headquarters_cell_r FROM organizations.organizations o
         WHERE EXISTS (SELECT 1 FROM organizations.territory_cells t WHERE t.organization_id = o.id)
           AND NOT EXISTS (SELECT 1 FROM organizations.parcels p WHERE p.organization_id = o.id AND p.home)
         ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .map_err(failed)?;
    for (domain, q, r) in homeless {
        let cells: Vec<(i32, i32)> =
            sqlx::query_as("SELECT cell_q, cell_r FROM organizations.territory_cells WHERE organization_id = $1")
                .bind(domain)
                .fetch_all(pool)
                .await
                .map_err(failed)?;
        let taken: Vec<(i32, i32)> = sqlx::query_as("SELECT seed_q, seed_r FROM organizations.parcels")
            .fetch_all(pool)
            .await
            .map_err(failed)?;
        let first = q.zip(r).map(|(q, r)| parcels.parcel_of(GridCell { q, r }));
        let mut shares: HashMap<GridCell, usize> = HashMap::new();
        for (q, r) in &cells {
            *shares.entry(parcels.parcel_of(GridCell { q: *q, r: *r })).or_default() += 1;
        }
        let count = shares.len();
        let free = shares.into_iter().filter(|(seed, _)| !taken.contains(&(seed.q, seed.r)));
        let home = free.max_by_key(|(seed, cells)| (Some(*seed) == first, *cells, seed.q, seed.r));
        let Some((home, _)) = home else {
            tracing::warn!("Domain {domain} has no free parcel to start from");
            continue;
        };
        let mut db = pool.acquire().await.map_err(failed)?;
        hold_home(&mut db, domain as u64, home).await.map_err(failed)?;
        tracing::info!("Domain {domain} keeps its {} cells, over {count} parcels", cells.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFERENCE: &str = include_str!("../../../tests/data/parcels.json");

    fn cells(range: std::ops::Range<i32>) -> impl Iterator<Item = GridCell> {
        let rs = range.clone();
        range.flat_map(move |q| rs.clone().map(move |r| GridCell { q, r }))
    }

    /// See `tests/data/parcels.py`.
    #[derive(serde::Deserialize)]
    struct Reference {
        world_seed: u64,
        /// The first cells of the squares looked at, and how many on each side.
        from: [[i32; 2]; 3],
        side: i32,
        /// The parcels met, and how many cells each has.
        parcels: Vec<[i32; 3]>,
        /// Which one each cell belongs to.
        cells: Vec<usize>,
    }

    #[test]
    fn parcels_are_those_of_the_reference() {
        let reference: Reference = serde_json::from_str(REFERENCE).unwrap();
        let parcels = Parcels::new(reference.world_seed);
        let mut expected = reference.cells.iter().map(|i| reference.parcels[*i]);
        for [q, r] in reference.from {
            for i in 0..reference.side * reference.side {
                let cell = GridCell { q: q + i / reference.side, r: r + i % reference.side };
                let [q, r, _] = expected.next().unwrap();
                assert_eq!(parcels.parcel_of(cell), GridCell { q, r }, "{cell:?}");
            }
        }
        assert_eq!(expected.next(), None);
        for [q, r, size] in reference.parcels {
            assert_eq!(parcels.cells_of(GridCell { q, r }).len(), size as usize);
        }
    }

    #[test]
    fn no_closer_seed_is_missed_whatever_the_secret() {
        for secret in [0, 1, 0x9e37_79b9_7f4a_7c15, u64::MAX] {
            let parcels = Parcels::new(secret);
            for cell in cells(-30..30) {
                let seed = parcels.parcel_of(cell);
                assert_eq!(parcels.parcel_of(seed), seed);
                let closest = cells(-7..8).map(|s| hex_distance(cell, parcels.seed_of_square(s.q, s.r)));
                assert_eq!(closest.min(), Some(hex_distance(cell, seed)));
            }
            let sizes = cells(-8..8).map(|s| parcels.cells_of(parcels.seed_of_square(s.q, s.r)).len());
            let (min, max) = sizes.fold((usize::MAX, 0), |(a, b), n| (a.min(n), b.max(n)));
            assert!(min > 45 && max < 170, "from {min} to {max} cells");
        }
    }

    #[test]
    fn another_secret_makes_another_map() {
        let [a, b] = [1, 2].map(Parcels::new);
        assert!(cells(-9..9).filter(|s| a.seed_of_square(s.q, s.r) != b.seed_of_square(s.q, s.r)).count() > 250);
    }
}
