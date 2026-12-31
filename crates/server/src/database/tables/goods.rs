//! The goods, by piles: `resources.item_instances`. Only `transfer` writes there, so nothing is
//! made or lost on the way, `spoil` for the freshness, and `wear_out`, `mend` and `remake` for the
//! state of an object.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use shared::{BuildingTypeEnum, EquipmentSlotEnum};
use shared::goods::{Pile, mean, pick, wear};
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

/// A material of an object.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub item: i32,
    pub quality: f64,
}

/// The history of an object, told only of those that wear out.
#[derive(Debug, Clone)]
pub struct Made {
    pub maker: (u64, String),
    pub parts: Vec<Part>,
    pub masterwork: bool,
}

/// What moves.
#[derive(Debug, Clone, Copy)]
pub enum Goods<'a> {
    /// Just made or gathered.
    New { item: i32, pile: Pile, made: Option<&'a Made> },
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

/// Where the goods of a lord are: on them, then in the farms of their domain, for a harvest stays
/// at its farm. Whoever changes them holds the lord first, and is then alone at the farms too.
pub async fn stores(db: &mut PgConnection, lord: u64) -> Result<Vec<Place>, sqlx::Error> {
    let farms: Vec<i64> = sqlx::query_scalar(
        "SELECT b.id FROM organizations.organizations o
         JOIN organizations.territory_cells t ON t.organization_id = o.id
         JOIN buildings.buildings_base b ON b.cell_q = t.cell_q AND b.cell_r = t.cell_r
         WHERE o.leader_unit_id = $1 AND o.organization_type_id BETWEEN 1 AND 19
           AND b.is_built AND b.building_type_id = $2 ORDER BY b.id",
    )
    .bind(lord as i64)
    .bind(i32::from(BuildingTypeEnum::Ferme.to_id()))
    .fetch_all(db)
    .await?;
    let farms = farms.into_iter().map(|id| Place::Building(id as u64));
    Ok([Place::Person(lord)].into_iter().chain(farms).collect())
}

/// Use up so many of an item, from the first of these places that have some. Gives their mean
/// quality, or nothing, and then nothing has changed, when there are not enough of them.
pub async fn take(
    db: &mut PgConnection,
    stores: &[Place],
    item: i32,
    quantity: i32,
    least: f64,
) -> Result<Option<f64>, sqlx::Error> {
    if stock(db, stores, least).await?.get(&item).copied().unwrap_or(0) < i64::from(quantity) {
        return Ok(None);
    }
    let (mut left, mut taken) = (quantity, Vec::new());
    for &from in stores {
        let there = stock(db, &[from], least).await?.get(&item).copied().unwrap_or(0);
        let quantity = there.min(i64::from(left)) as i32;
        if quantity > 0
            && let Some(quality) =
                transfer(db, Goods::Some { from, item, quantity, least }, None).await?
        {
            left -= quantity;
            taken.push((quantity, quality));
        }
    }
    Ok(Some(mean(taken)))
}

/// A building goes: what was in it goes to the lord of the land, or stays on the ground.
pub async fn clear_out(db: &mut PgConnection, building: u64) -> Result<(), sqlx::Error> {
    let there: Option<(i32, i32, Option<i64>)> = sqlx::query_as(
        "SELECT b.cell_q, b.cell_r, o.leader_unit_id FROM buildings.buildings_base b
         LEFT JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
         LEFT JOIN organizations.organizations o ON o.id = t.organization_id
         WHERE b.id = $1",
    )
    .bind(building as i64)
    .fetch_optional(&mut *db)
    .await?;
    let Some((q, r, lord)) = there else { return Ok(()) };
    let to = lord.map_or(Place::Cell(GridCell { q, r }), |lord| Place::Person(lord as u64));
    hold(db, &[to]).await?;
    transfer(db, Goods::All { from: Place::Building(building) }, Some(to)).await?;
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
    goods: Goods<'_>,
    to: Option<Place>,
) -> Result<Option<f64>, sqlx::Error> {
    let (from, item, quantity, least) = match goods {
        Goods::New { item, pile, made } => {
            if let Some(to) = to {
                hold(db, &[to]).await?;
                let wears = "SELECT wear_class IS NOT NULL FROM resources.items WHERE id = $1";
                let wears = sqlx::query_scalar(wears).bind(item).fetch_one(&mut *db).await?;
                let now = "SELECT extract(epoch FROM now())::float8";
                let computed_at = sqlx::query_scalar(now).fetch_one(&mut *db).await?;
                put(db, to, item, pile, computed_at, wears, made).await?;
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
            // The very same object goes there, and nobody has it on them any more.
            Some(to) if row.wears => {
                sqlx::query("DELETE FROM units.unit_equipment WHERE item_instance_id = $1")
                    .bind(row.id)
                    .execute(&mut *db)
                    .await?;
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
                put(db, to, row.item_id, part, row.computed_at, false, None).await?;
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
    made: Option<&Made>,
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
    let made = made.filter(|_| wears);
    let parts = made.map_or("[]".into(), |made| serde_json::to_string(&made.parts).unwrap());
    sqlx::query(
        "INSERT INTO resources.item_instances
             (item_id, quantity, quality, freshness, computed_at,
              owner_unit_id, building_id, world_cell_q, world_cell_r,
              maker_id, maker_name, made_of, masterwork)
         SELECT $1, $2, $3, $4, to_timestamp($5), $6, $7, $8, $9, $11, $12, $13::jsonb, $14
         FROM generate_series(1, $10)",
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
    .bind(made.map(|made| made.maker.0 as i64))
    .bind(made.map(|made| &made.maker.1))
    .bind(parts)
    .bind(made.is_some_and(|made| made.masterwork))
    .execute(db)
    .await?;
    Ok(())
}

/// Goods that go bad, as far as that goes.
#[derive(Debug, Clone, FromRow)]
pub struct Perishable {
    id: i64,
    quantity: i32,
    pub freshness: f64,
    /// The part of its freshness it loses in a day.
    pub per_day: f64,
    pub keeps_as: Option<String>,
    /// Since the freshness was right.
    pub days: f64,
}

/// Under this change of freshness, a pile is left as it is until it has changed more: rounding
/// it again and again would add up.
const LEAST_CHANGE: f64 = 0.01;

/// The time gone by takes its share of the freshness of the goods of a place, which `left` tells.
/// What is rotten goes away: gives how many items did. To be called in a transaction.
pub async fn spoil(
    db: &mut PgConnection,
    place: Place,
    left: impl Fn(&Perishable) -> f64,
) -> Result<i32, sqlx::Error> {
    hold(db, &[place]).await?;
    let piles: Vec<Perishable> = sqlx::query_as(&format!(
        "SELECT x.id, x.quantity, x.freshness::float8 AS freshness,
                i.base_decay_rate_per_day::float8 AS per_day, i.keeps_as,
                greatest(0, extract(epoch FROM now() - x.computed_at) / 86400)::float8 AS days
         FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
         WHERE {} AND i.is_perishable AND i.base_decay_rate_per_day > 0",
        place.condition(),
    ))
    .fetch_all(&mut *db)
    .await?;
    let (mut ids, mut fresh, mut rotten, mut count) = (vec![], vec![], vec![], 0);
    for pile in &piles {
        let left = left(pile);
        if left <= 0.0 {
            rotten.push(pile.id);
            count += pile.quantity;
        } else if pile.freshness - left >= LEAST_CHANGE {
            ids.push(pile.id);
            fresh.push(left as f32);
        }
    }
    if !ids.is_empty() {
        sqlx::query(
            "UPDATE resources.item_instances x SET freshness = n.freshness, computed_at = now()
             FROM unnest($1::bigint[], $2::real[]) AS n (id, freshness) WHERE x.id = n.id",
        )
        .bind(&ids)
        .bind(&fresh)
        .execute(&mut *db)
        .await?;
    }
    if !rotten.is_empty() {
        sqlx::query("DELETE FROM resources.item_instances WHERE id = ANY($1)")
            .bind(&rotten)
            .execute(db)
            .await?;
    }
    Ok(count)
}

/// Use objects: each loses condition for so much use, in the unit of its class. To be called in a
/// transaction that holds the goods they are among.
pub async fn wear_out(db: &mut PgConnection, used: &[(u64, f64)]) -> Result<(), sqlx::Error> {
    for &(id, amount) in used {
        let object: Option<(f32, f32, String, String)> = sqlx::query_as(
            "SELECT x.quality, x.condition, i.wear_class, i.wear_material
             FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
             WHERE x.id = $1 AND i.wear_class IS NOT NULL",
        )
        .bind(id as i64)
        .fetch_optional(&mut *db)
        .await?;
        let Some((quality, condition, class, material)) = object else {
            continue;
        };
        let left = wear(&class, condition.into(), quality.into(), amount, &material);
        sqlx::query("UPDATE resources.item_instances SET condition = $2 WHERE id = $1")
            .bind(id as i64)
            .bind(left as f32)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}

/// An object that wears out, as far as its repair goes.
#[derive(Debug, Clone, FromRow)]
pub struct Worn {
    pub id: i64,
    pub item_id: i32,
    pub condition: f32,
    pub condition_max: f32,
}

const WORN: &str = "SELECT x.id, x.item_id, x.condition, x.condition_max
    FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
    WHERE i.wear_class IS NOT NULL";

/// The objects of someone under a condition, the worst first. Not those being repaired.
pub async fn worn_objects(
    db: &mut PgConnection,
    owner: u64,
    below: f64,
) -> Result<Vec<Worn>, sqlx::Error> {
    sqlx::query_as(&format!(
        "{WORN} AND x.owner_unit_id = $1 AND x.condition < $2 AND NOT EXISTS (
             SELECT FROM actions.repair_actions r
             JOIN actions.scheduled_actions a ON a.id = r.action_id
             WHERE r.item_instance_id = x.id AND a.status_id IN (1, 2))
         ORDER BY x.condition, x.id",
    ))
    .bind(owner as i64)
    .bind(below as f32)
    .fetch_all(db)
    .await
}

/// One of them, if someone still has it.
pub async fn worn_object(
    db: &mut PgConnection,
    owner: u64,
    id: u64,
) -> Result<Option<Worn>, sqlx::Error> {
    sqlx::query_as(&format!("{WORN} AND x.owner_unit_id = $1 AND x.id = $2"))
        .bind(owner as i64)
        .bind(id as i64)
        .fetch_optional(db)
        .await
}

/// Give an object a new condition, which is the best it will have from now on.
pub async fn mend(db: &mut PgConnection, id: i64, condition: f64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE resources.item_instances SET condition = $2, condition_max = $2 WHERE id = $1",
    )
    .bind(id)
    .bind(condition as f32)
    .execute(db)
    .await?;
    Ok(())
}

/// Make an object again, as new: the one who has it keeps it.
pub async fn remake(
    db: &mut PgConnection,
    id: i64,
    quality: f64,
    made: &Made,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE resources.item_instances
         SET condition = 100, condition_max = 100, quality = $2, computed_at = now(),
             maker_id = $3, maker_name = $4, made_of = $5::jsonb, masterwork = $6
         WHERE id = $1",
    )
    .bind(id)
    .bind(quality as f32)
    .bind(made.maker.0 as i64)
    .bind(&made.maker.1)
    .bind(serde_json::to_string(&made.parts).unwrap())
    .bind(made.masterwork)
    .execute(db)
    .await?;
    Ok(())
}

/// The conditions of several places, at least one of them.
fn at_one_of(places: &[Place]) -> String {
    let each: Vec<String> = places.iter().map(|place| format!("({})", place.condition())).collect();
    format!("({})", each.join(" OR "))
}

/// How many of each item are at these places, of this quality at least.
pub async fn stock(
    db: &mut PgConnection,
    places: &[Place],
    least: f64,
) -> Result<HashMap<i32, i64>, sqlx::Error> {
    let counts: Vec<(i32, i64)> = sqlx::query_as(&format!(
        "SELECT x.item_id, sum(x.quantity) FROM resources.item_instances x
         WHERE {} AND x.quality >= $1 GROUP BY 1",
        at_one_of(places),
    ))
    .bind(least)
    .fetch_all(db)
    .await?;
    Ok(counts.into_iter().collect())
}

/// How many of each item at these places are less fresh than that.
pub async fn stale(
    db: &mut PgConnection,
    places: &[Place],
    below: f64,
) -> Result<HashMap<i32, i64>, sqlx::Error> {
    let counts: Vec<(i32, i64)> = sqlx::query_as(&format!(
        "SELECT x.item_id, sum(x.quantity) FROM resources.item_instances x
         WHERE {} AND x.freshness < $1 GROUP BY 1",
        at_one_of(places),
    ))
    .bind(below)
    .fetch_all(db)
    .await?;
    Ok(counts.into_iter().collect())
}

/// The quality of what `take` would use, as far as there is some: nothing changes.
pub async fn quality_ahead(
    db: &mut PgConnection,
    stores: &[Place],
    item: i32,
    quantity: i32,
    least: f64,
) -> Result<Vec<(i32, f64)>, sqlx::Error> {
    let mut ahead: Vec<(i32, f64)> = Vec::new();
    for from in stores {
        let left = quantity - ahead.iter().map(|part| part.0).sum::<i32>();
        if left > 0 {
            ahead.extend(quality_at(db, *from, item, left, least).await?);
        }
    }
    Ok(ahead)
}

async fn quality_at(
    db: &mut PgConnection,
    from: Place,
    item: i32,
    quantity: i32,
    least: f64,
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
    let picked = pick(&piles, quantity, least);
    Ok(picked.into_iter().map(|(i, taken)| (taken, piles[i].quality)).collect())
}

/// A row of the inventory.
#[derive(FromRow)]
struct Object {
    id: i64,
    item_id: i32,
    quantity: i32,
    quality: f32,
    freshness: f32,
    weight: f64,
    condition: f32,
    condition_max: f32,
    maker_name: Option<String>,
    made_at: i64,
    made_of: String,
    masterwork: bool,
    wearer: Option<i64>,
    slot: Option<i16>,
    stored_q: Option<i32>,
    stored_r: Option<i32>,
}

/// What someone has, pile by pile, for their player. What a lord lends is there too, and what is
/// in their farms.
pub async fn inventory(
    db: &mut PgConnection,
    unit: u64,
) -> Result<Vec<InventoryItemData>, sqlx::Error> {
    let places = stores(db, unit).await?;
    let rows: Vec<Object> = sqlx::query_as(&format!(
        "SELECT x.id, x.item_id, x.quantity, x.quality, x.freshness,
                i.weight_kg::float8 AS weight, x.condition, x.condition_max, x.maker_name,
                x.made_of::text AS made_of, x.masterwork,
                extract(epoch FROM x.computed_at)::bigint AS made_at, e.unit_id AS wearer,
                e.equipment_slot_id AS slot, b.cell_q AS stored_q, b.cell_r AS stored_r
         FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
         LEFT JOIN units.unit_equipment e ON e.item_instance_id = x.id
         LEFT JOIN buildings.buildings_base b ON b.id = x.building_id
         WHERE {} ORDER BY x.item_id, x.quality DESC, x.id",
        at_one_of(&places),
    ))
    .fetch_all(db)
    .await?;
    let read = |row: Object| InventoryItemData {
        instance_id: row.id as u64,
        item_id: row.item_id,
        quantity: row.quantity,
        quality: row.quality,
        freshness: row.freshness,
        weight_kg: row.weight as f32,
        condition: row.condition,
        condition_max: row.condition_max,
        // An object does not go bad: this is when it was made.
        made_at: row.maker_name.is_some().then_some(row.made_at as u64),
        days_left: None,
        maker: row.maker_name,
        made_of: serde_json::from_str::<Vec<Part>>(&row.made_of)
            .unwrap_or_default()
            .iter()
            .map(|part| (part.item, part.quality as f32))
            .collect(),
        masterwork: row.masterwork,
        worn: row.wearer.zip(row.slot.and_then(EquipmentSlotEnum::from_id))
            .map(|(id, slot)| (id as u64, slot)),
        stored: row.stored_q.zip(row.stored_r).map(|(q, r)| GridCell { q, r }),
    };
    Ok(rows.into_iter().map(read).collect())
}
