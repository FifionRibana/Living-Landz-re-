//! What a domain lives on. There is no warehouse yet: all harvests and crafts go to the lord, so
//! people eat, drink and heat from the lord's belongings. The day a warehouse exists, only this
//! file changes.

use shared::people::{Catalogue, Need, Stores};
use sqlx::PgConnection;

use crate::database::tables::consume_items;

pub async fn open_stores(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    domain: i64,
    lord: u64,
) -> Result<Stores, sqlx::Error> {
    let useful: Vec<i32> = catalogue.goods.iter().map(|good| good.item).collect();
    let items: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT item_id, count(*) FROM resources.item_instances
         WHERE owner_unit_id = $1 AND item_id = ANY($2) GROUP BY item_id",
    )
    .bind(lord as i64)
    .bind(&useful)
    .fetch_all(&mut *db)
    .await?;
    let started: Vec<(String, String, f64)> = sqlx::query_as(
        "SELECT n.slug, g.food_group, g.parts FROM organizations.started_goods g
         JOIN units.needs n ON n.id = g.need_id WHERE g.organization_id = $1",
    )
    .bind(domain)
    .fetch_all(db)
    .await?;
    Ok(Stores {
        items: items.into_iter().collect(),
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
    for (&item, &count) in &stores.used {
        // Fewer are there if a craft took some meanwhile: people had the last bite.
        consume_items(db, lord, item, count as i32).await?;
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
