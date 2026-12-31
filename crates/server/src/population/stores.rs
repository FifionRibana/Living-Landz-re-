//! What a domain lives on. Harvests go to the farm and all the rest to the lord: people eat, drink
//! and heat from the lord's belongings, then from the farms. The best building of the domain keeps them: see `keeping.rs`.

use shared::goods::{WEAR, draw};
use shared::people::{Catalogue, Need, Stores, settings};
use sqlx::PgConnection;

use crate::database::tables::{stale, stock, stores as places_of, take as take_away};

pub async fn open_stores(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    domain: i64,
    lord: u64,
) -> Result<Stores, sqlx::Error> {
    let useful: Vec<i32> = catalogue.goods.iter().map(|good| good.item).collect();
    let places = places_of(&mut *db, lord).await?;
    let mut items = stock(&mut *db, &places, 0.0).await?;
    items.retain(|item, _| useful.contains(item));
    let stale = stale(&mut *db, &places, WEAR.freshness.stale_below).await?;
    let started: Vec<(String, String, f64)> = sqlx::query_as(
        "SELECT n.slug, g.food_group, g.parts FROM organizations.started_goods g
         JOIN units.needs n ON n.id = g.need_id WHERE g.organization_id = $1",
    )
    .bind(domain)
    .fetch_all(db)
    .await?;
    Ok(Stores {
        items: items.into_iter().collect(),
        stale,
        started: started
            .into_iter()
            .filter_map(|(need, group, parts)| Some(((Need::from_slug(&need)?, group), parts)))
            .collect(),
        ..Default::default()
    })
}

/// Take away what was used, the oldest first, and keep what is left of the started items.
pub async fn close_stores(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    domain: i64,
    lord: u64,
    stores: &Stores,
) -> Result<(), sqlx::Error> {
    let places = places_of(&mut *db, lord).await?;
    for (&item, &count) in &stores.used {
        if take_away(db, &places, item, count as i32, 0.0).await?.is_none() {
            // A craft took some meanwhile: people had the last bite.
            let left = stock(db, &places, 0.0).await?.get(&item).copied().unwrap_or(0);
            take_away(db, &places, item, left as i32, 0.0).await?;
        }
    }
    let (mut needs, mut groups, mut parts) = (vec![], vec![], vec![]);
    for ((need, group), left) in &stores.started {
        if let Some(rule) = catalogue.needs.iter().find(|rule| rule.need == *need) {
            needs.push(rule.id);
            groups.push(group.as_str());
            parts.push(*left);
        }
    }
    sqlx::query(
        "INSERT INTO organizations.started_goods (organization_id, need_id, food_group, parts)
         SELECT $1, * FROM unnest($2::smallint[], $3::varchar[], $4::float8[])
         ON CONFLICT (organization_id, need_id, food_group) DO UPDATE SET parts = EXCLUDED.parts",
    )
    .bind(domain)
    .bind(&needs)
    .bind(&groups)
    .bind(&parts)
    .execute(db)
    .await?;
    Ok(())
}

/// Take parts of materials for a repair: the last item begun waits for the next one. Gives the
/// quality of each, with the item and the number of whole ones taken, or nothing, and then nothing has
/// changed, when some are missing. Without `take`, only says so.
pub async fn take_parts(
    db: &mut PgConnection,
    domain: i64,
    lord: u64,
    needs: &[(i32, f64)],
    take: bool,
) -> Result<Option<Vec<(i32, i32, f64)>>, sqlx::Error> {
    let places = places_of(&mut *db, lord).await?;
    let there = stock(db, &places, 0.0).await?;
    let started: Vec<(i32, f64)> = sqlx::query_as(
        "SELECT item_id, parts FROM organizations.started_materials WHERE organization_id = $1",
    )
    .bind(domain)
    .fetch_all(&mut *db)
    .await?;
    let mut drawn = Vec::new();
    for &(item, needed) in needs {
        let begun = started.iter().find(|one| one.0 == item).map_or(0.0, |one| one.1);
        let (whole, left) = draw(begun, needed);
        if there.get(&item).copied().unwrap_or(0) < i64::from(whole) {
            return Ok(None);
        }
        drawn.push((item, whole, left));
    }
    let mut taken = Vec::new();
    for (item, quantity, left) in drawn.into_iter().filter(|_| take) {
        // The quality of the one begun before is not kept.
        let quality = if quantity > 0 { take_away(db, &places, item, quantity, 0.0).await? } else { None };
        taken.push((item, quantity, quality.unwrap_or(settings::ORDINARY_QUALITY)));
        sqlx::query(
            "INSERT INTO organizations.started_materials (organization_id, item_id, parts)
             VALUES ($1, $2, $3)
             ON CONFLICT (organization_id, item_id) DO UPDATE SET parts = EXCLUDED.parts",
        )
        .bind(domain)
        .bind(item)
        .bind(left)
        .execute(&mut *db)
        .await?;
    }
    Ok(Some(taken))
}
