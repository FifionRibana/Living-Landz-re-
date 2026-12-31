//! What the server reads and writes of the goods, on a real database: see `common`.

mod common;

use common::on_new_database;
use server::database::tables::ResourcesTable;
use sqlx::Executor;

#[tokio::test]
async fn numbers_are_read_as_they_are_written() {
    on_new_database("reading", |pool| async move {
        pool.execute(
            "INSERT INTO resources.item_types (id, name) VALUES (2, 'Consumable') ON CONFLICT DO NOTHING;
             INSERT INTO resources.items
                 (id, name, item_type_id, weight_kg, volume_liters, base_decay_rate_per_day, is_perishable, description)
             VALUES (1, 'Apple', 2, 0.2, 0.3, 0.15, true, '');
             INSERT INTO resources.item_instances
                 (item_id, quality, current_decay, last_decay_update, owner_unit_id)
             VALUES (1, 0.64, 0.25, now(), 7);",
        )
        .await
        .unwrap();
        let items = ResourcesTable::new(pool).load_items_for_unit(7).await.unwrap();
        let [apple] = items.as_slice() else { panic!("{items:?}") };
        assert_eq!((apple.instance.quality, apple.instance.current_decay), (0.64, 0.25));
        let kind = &apple.definition;
        assert_eq!((kind.weight_kg, kind.volume_liters), (0.2, 0.3));
        assert_eq!(kind.base_decay_rate_per_day, 0.15);
    })
    .await;
}
