//! The goods, by piles: `resources.item_instances`. Only `transfer` writes there, so nothing is
//! made or lost on the way.

use std::collections::HashMap;

use shared::goods::{Pile, mean, pick};
use shared::grid::GridCell;
use shared::protocol::InventoryItemData;
use sqlx::{FromRow, PgConnection};

/// Where goods are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Person(u64),
    Building(u64),
    Cell(GridCell),
}

impl Place {
    /// As the columns say it: owner, building, and the two of the cell.
    fn columns(self) -> (Option<i64>, Option<i64>, Option<i32>, Option<i32>) {
        match self {
            Self::Person(id) => (Some(id as i64), None, None, None),
            Self::Building(id) => (None, Some(id as i64), None, None),
            Self::Cell(cell) => (None, None, Some(cell.q), Some(cell.r)),
        }
    }

    /// Written out rather than bound, for each kind of place has its own index.
    fn condition(self) -> String {
        match self {
            Self::Person(id) => format!("x.owner_unit_id = {id}"),
            Self::Building(id) => format!("x.building_id = {id}"),
            Self::Cell(cell) => format!("x.world_cell_q = {} AND x.world_cell_r = {}", cell.q, cell.r),
        }
    }
}

/// What moves.
#[derive(Debug, Clone, Copy)]
pub enum Goods {
    /// Just made or gathered.
    New { item: i32, pile: Pile },
    /// So many of an item, the oldest first, none of them under this quality.
    Some { from: Place, item: i32, quantity: i32, least: f64 },
    /// Everything there is.
    All { from: Place },
}

/// A row of the table.
#[derive(Debug, Clone, FromRow)]
struct Row {
    id: i64,
    item_id: i32,
    quantity: i32,
    quality: f32,
    freshness: f32,
    /// When the freshness was right, in seconds.
    computed_at: f64,
    /// It wears out: it has a history of its own, and never joins a pile.
    wears: bool,
}

impl Row {
    fn pile(&self) -> Pile {
        Pile {
            quantity: self.quantity,
            quality: self.quality.into(),
            freshness: self.freshness.into(),
        }
    }
}

/// Until the end of the transaction, nobody else touches the goods of these places. A transaction
/// that changes people as well calls it first: always in this order, two of them never wait for
/// each other.
pub async fn hold(db: &mut PgConnection, places: &[Place]) -> Result<(), sqlx::Error> {
    let names: Vec<String> = places.iter().map(|place| place.condition()).collect();
    sqlx::query(
        "SELECT pg_advisory_xact_lock(key) FROM (
             SELECT hashtextextended(name, 0) AS key FROM unnest($1::text[]) name ORDER BY 1) k",
    )
    .bind(names)
    .execute(db)
    .await?;
    Ok(())
}

/// What is at a place, the oldest first.
async fn read(
    db: &mut PgConnection,
    place: Place,
    item: Option<i32>,
) -> Result<Vec<Row>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT x.id, x.item_id, x.quantity, x.quality, x.freshness,
                extract(epoch FROM x.computed_at)::float8 AS computed_at,
                i.wear_class IS NOT NULL AS wears
         FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
         WHERE {} AND ($1::int IS NULL OR x.item_id = $1)
         ORDER BY x.computed_at, x.id",
        place.condition(),
    ))
    .bind(item)
    .fetch_all(db)
    .await
}

/// Add goods to a place, take them away, or move them: the only way to change the goods. To be
/// called in a transaction. Gives their mean quality, or nothing, and then nothing has changed,
/// when there are not enough of them. With no place to go to, they are used up.
pub async fn transfer(
    db: &mut PgConnection,
    goods: Goods,
    to: Option<Place>,
) -> Result<Option<f64>, sqlx::Error> {
    let (from, item, quantity, least) = match goods {
        Goods::New { item, pile } => {
            if let Some(to) = to {
                hold(db, &[to]).await?;
                let wears = "SELECT wear_class IS NOT NULL FROM resources.items WHERE id = $1";
                let wears = sqlx::query_scalar(wears).bind(item).fetch_one(&mut *db).await?;
                let now = "SELECT extract(epoch FROM now())::float8";
                let computed_at = sqlx::query_scalar(now).fetch_one(&mut *db).await?;
                put(db, to, item, pile, computed_at, wears).await?;
            }
            return Ok(Some(pile.quality));
        }
        Goods::Some { from, item, quantity, least } => (from, Some(item), quantity, least),
        Goods::All { from } => (from, None, i32::MAX, 0.0),
    };
    if to == Some(from) {
        return Ok(None);
    }

    hold(db, &[&[from][..], to.as_slice()].concat()).await?;
    let rows = read(db, from, item).await?;
    let piles: Vec<Pile> = rows.iter().map(Row::pile).collect();
    let picked = match goods {
        Goods::All { .. } => piles.iter().map(|pile| pile.quantity).enumerate().collect(),
        _ => pick(&piles, quantity, least),
    };
    let found: i32 = picked.iter().map(|&(_, taken)| taken).sum();
    if item.is_some() && found < quantity {
        return Ok(None);
    }
    for &(i, taken) in &picked {
        let row = &rows[i];
        match to {
            // The very same object goes there.
            Some(to) if row.wears => {
                let (owner, building, q, r) = to.columns();
                sqlx::query(
                    "UPDATE resources.item_instances
                     SET owner_unit_id = $2, building_id = $3, world_cell_q = $4, world_cell_r = $5
                     WHERE id = $1",
                )
                .bind(row.id)
                .bind(owner)
                .bind(building)
                .bind(q)
                .bind(r)
                .execute(&mut *db)
                .await?;
                continue;
            }
            Some(to) => {
                let part = Pile { quantity: taken, ..piles[i] };
                put(db, to, row.item_id, part, row.computed_at, false).await?;
            }
            None => {}
        }
        let change = if taken == row.quantity {
            "DELETE FROM resources.item_instances WHERE id = $1 AND quantity = $2"
        } else {
            "UPDATE resources.item_instances SET quantity = quantity - $2 WHERE id = $1"
        };
        sqlx::query(change).bind(row.id).bind(taken).execute(&mut *db).await?;
    }
    Ok(Some(mean(picked.iter().map(|&(i, taken)| (taken, piles[i].quality)))))
}

/// Put goods down, on the pile they look like if there is one.
async fn put(
    db: &mut PgConnection,
    to: Place,
    item: i32,
    pile: Pile,
    computed_at: f64,
    wears: bool,
) -> Result<(), sqlx::Error> {
    if pile.quantity <= 0 {
        return Ok(());
    }
    let there = if wears { vec![] } else { read(db, to, Some(item)).await? };
    if let Some(row) = there.iter().find(|row| row.pile().joins(&pile)) {
        let all = row.pile().with(pile);
        let computed_at = mean([(row.quantity, row.computed_at), (pile.quantity, computed_at)]);
        sqlx::query(
            "UPDATE resources.item_instances
             SET quantity = $2, quality = $3, freshness = $4, computed_at = to_timestamp($5)
             WHERE id = $1",
        )
        .bind(row.id)
        .bind(all.quantity)
        .bind(all.quality as f32)
        .bind(all.freshness as f32)
        .bind(computed_at)
        .execute(db)
        .await?;
        return Ok(());
    }
    let (rows, each) = if wears { (pile.quantity, 1) } else { (1, pile.quantity) };
    let (owner, building, q, r) = to.columns();
    sqlx::query(
        "INSERT INTO resources.item_instances
             (item_id, quantity, quality, freshness, computed_at,
              owner_unit_id, building_id, world_cell_q, world_cell_r)
         SELECT $1, $2, $3, $4, to_timestamp($5), $6, $7, $8, $9 FROM generate_series(1, $10)",
    )
    .bind(item)
    .bind(each)
    .bind(pile.quality as f32)
    .bind(pile.freshness as f32)
    .bind(computed_at)
    .bind(owner)
    .bind(building)
    .bind(q)
    .bind(r)
    .bind(rows)
    .execute(db)
    .await?;
    Ok(())
}

/// How many of each item are at a place.
pub async fn stock(db: &mut PgConnection, place: Place) -> Result<HashMap<i32, i64>, sqlx::Error> {
    let counts: Vec<(i32, i64)> = sqlx::query_as(&format!(
        "SELECT x.item_id, sum(x.quantity) FROM resources.item_instances x WHERE {} GROUP BY 1",
        place.condition(),
    ))
    .fetch_all(db)
    .await?;
    Ok(counts.into_iter().collect())
}

/// The mean quality of what `transfer` would take, as far as there is some: nothing changes.
pub async fn quality_ahead(
    db: &mut PgConnection,
    from: Place,
    item: i32,
    quantity: i32,
) -> Result<Vec<(i32, f64)>, sqlx::Error> {
    let piles: Vec<(i32, f32, f32)> = sqlx::query_as(&format!(
        "SELECT x.quantity, x.quality, x.freshness FROM resources.item_instances x
         WHERE {} AND x.item_id = $1 ORDER BY x.computed_at, x.id",
        from.condition(),
    ))
    .bind(item)
    .fetch_all(db)
    .await?;
    let pile = |&(quantity, quality, freshness): &(i32, f32, f32)| Pile {
        quantity,
        quality: quality.into(),
        freshness: freshness.into(),
    };
    let piles: Vec<Pile> = piles.iter().map(pile).collect();
    let picked = pick(&piles, quantity, 0.0);
    Ok(picked.into_iter().map(|(i, taken)| (taken, piles[i].quality)).collect())
}

/// What someone has, pile by pile, for their player.
pub async fn inventory(
    db: &mut PgConnection,
    unit: u64,
) -> Result<Vec<InventoryItemData>, sqlx::Error> {
    let rows: Vec<(i64, i32, i32, f32, f32, f64)> = sqlx::query_as(
        "SELECT x.id, x.item_id, x.quantity, x.quality, x.freshness, i.weight_kg::float8
         FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
         WHERE x.owner_unit_id = $1 ORDER BY x.item_id, x.quality DESC, x.id",
    )
    .bind(unit as i64)
    .fetch_all(db)
    .await?;
    let read = |(id, item_id, quantity, quality, freshness, weight)| InventoryItemData {
        instance_id: id as u64,
        item_id,
        quantity,
        quality,
        freshness,
        weight_kg: weight as f32,
        is_equipped: false,
        equipment_slot: None,
    };
    Ok(rows.into_iter().map(read).collect())
}
