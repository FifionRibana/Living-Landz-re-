//! What the server reads and writes of the goods, on a real database: see `common`.

mod common;

use common::on_new_database;
use server::database::tables::{
    Goods, Made, Part, Place, equip, inventory, stock, tools, transfer, wear_out,
};
use shared::EquipmentSlotEnum::MainHand;
use shared::goods::Pile;
use shared::grid::GridCell;
use sqlx::{PgConnection, PgPool};

/// An apple, a hammer, two people, and goods as they were: one row for each.
const BEFORE: &str = "
    INSERT INTO resources.item_types (id, name) VALUES (2, 'Consumable') ON CONFLICT DO NOTHING;
    INSERT INTO resources.items
        (id, slug, name, item_type_id, weight_kg, volume_liters, base_decay_rate_per_day, is_perishable, description)
    VALUES (1, 'apple', 'Apple', 2, 0.2, 0.3, 0.15, true, ''),
           (2, 'hammer', 'Hammer', 2, 1.5, 1, 0, false, '');
    INSERT INTO resources.equipment_slots (id, name) VALUES (6, 'MainHand') ON CONFLICT DO NOTHING;
    INSERT INTO units.professions (id, name) VALUES (0, 'Unknown') ON CONFLICT DO NOTHING;
    INSERT INTO units.units
        (id, first_name, last_name, current_cell_q, current_cell_r, current_chunk_x, current_chunk_y, born_at)
    VALUES (7, 'Aude', 'A', 0, 0, 0, 0, now()), (8, 'Remi', 'B', 0, 0, 0, 0, now());
    INSERT INTO resources.item_instances (item_id, quality, current_decay, last_decay_update, owner_unit_id)
    SELECT 1, 0.64, 0, now(), 7 FROM generate_series(1, 180);
    INSERT INTO resources.item_instances (item_id, quality, owner_unit_id)
    VALUES (1, 0.2, 7), (2, 0.5, 7), (2, 0.5, 7), (1, 0.5, 999), (1, 0.5, NULL);";

const AUDE: Place = Place::Person(7);
const REMI: Place = Place::Person(8);
const APPLE: i32 = 1;
const HAMMER: i32 = 2;

async fn count(db: &mut PgConnection, place: Place, item: i32) -> i64 {
    stock(db, place, 0.0).await.unwrap().get(&item).copied().unwrap_or(0)
}

/// How many piles, at all places.
async fn piles(pool: &PgPool) -> i64 {
    let all = "SELECT count(*) FROM resources.item_instances";
    sqlx::query_scalar(all).fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn the_goods_of_before_are_in_piles() {
    on_new_database("before", BEFORE, |pool| async move {
        let mut db = pool.acquire().await.unwrap();
        let has = inventory(&mut db, 7).await.unwrap();
        let has: Vec<_> = has.iter().map(|p| (p.item_id, p.quantity, p.quality)).collect();
        // The hammers wear out: each on its own. The apple of nobody is gone.
        assert_eq!(has, [(1, 180, 64.0), (1, 1, 20.0), (2, 1, 50.0), (2, 1, 50.0)]);
        assert_eq!(piles(&pool).await, 4);
        let apple = &inventory(&mut db, 7).await.unwrap()[0];
        assert_eq!((apple.weight_kg, apple.freshness), (0.2, 100.0));
    })
    .await;
}

#[tokio::test]
async fn goods_join_move_and_are_used() {
    on_new_database("moves", BEFORE, |pool| async move {
        let mut db = pool.acquire().await.unwrap();
        let some = |from, item, quantity, least| Goods::Some { from, item, quantity, least };

        let new = Goods::New { item: APPLE, pile: Pile::fresh(20, 61.0), made: None };
        transfer(&mut db, new, Some(AUDE)).await.unwrap();
        assert_eq!(piles(&pool).await, 4);
        assert_eq!(count(&mut db, AUDE, APPLE).await, 201);

        // Not enough of that quality: nothing changes.
        let taken = transfer(&mut db, some(AUDE, APPLE, 201, 50.0), Some(REMI)).await.unwrap();
        assert_eq!(taken, None);
        assert_eq!(count(&mut db, AUDE, APPLE).await, 201);

        let cell = Place::Cell(GridCell { q: 3, r: -2 });
        let taken = transfer(&mut db, some(AUDE, APPLE, 30, 50.0), Some(cell)).await.unwrap();
        assert!((taken.unwrap() - 63.7).abs() < 0.01, "{taken:?}");
        assert_eq!(count(&mut db, cell, APPLE).await, 30);
        transfer(&mut db, some(cell, APPLE, 10, 0.0), None).await.unwrap().unwrap();
        assert_eq!(count(&mut db, cell, APPLE).await, 20);

        // The very same hammer changes hands.
        let hammers = "SELECT array_agg(id ORDER BY id) FROM resources.item_instances WHERE item_id = 2";
        let before: Vec<i64> = sqlx::query_scalar(hammers).fetch_one(&pool).await.unwrap();
        transfer(&mut db, some(AUDE, HAMMER, 1, 0.0), Some(REMI)).await.unwrap().unwrap();
        assert_eq!(count(&mut db, REMI, HAMMER).await, 1);
        transfer(&mut db, Goods::All { from: AUDE }, Some(REMI)).await.unwrap();
        assert_eq!(count(&mut db, AUDE, APPLE).await, 0);
        assert_eq!(count(&mut db, REMI, APPLE).await, 171);
        assert_eq!(count(&mut db, REMI, HAMMER).await, 2);
        let after: Vec<i64> = sqlx::query_scalar(hammers).fetch_one(&pool).await.unwrap();
        assert_eq!(before, after);
        let new = Goods::New { item: HAMMER, pile: Pile::fresh(3, 50.0), made: None };
        transfer(&mut db, new, Some(REMI)).await.unwrap();
        assert_eq!(count(&mut db, REMI, HAMMER).await, 5);
        assert_eq!(piles(&pool).await, 5 + 2 + 1);
    })
    .await;
}

/// 10,000 moves, some refused: not one apple more or fewer than what came in and went out.
#[tokio::test]
async fn no_unit_is_made_or_lost() {
    on_new_database("random", BEFORE, |pool| async move {
        let mut tx = pool.begin().await.unwrap();
        let places = [AUDE, REMI, Place::Cell(GridCell { q: 0, r: 0 })];
        let mut seed = 1_u32;
        let mut draw = |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % below
        };
        let mut expected = 181;
        for step in 1..=10_000 {
            let quantity = draw(40) as i32 + 1;
            let [from, to] = [places[draw(3) as usize], places[draw(3) as usize]];
            let least = f64::from(draw(100));
            let some = Goods::Some { from, item: APPLE, quantity, least };
            match draw(3) {
                0 => {
                    let freshness = f64::from(draw(101));
                    let pile = Pile { quantity, quality: least, freshness };
                    transfer(&mut tx, Goods::New { item: APPLE, pile, made: None }, Some(to)).await.unwrap();
                    expected += i64::from(quantity);
                }
                1 => {
                    if transfer(&mut tx, some, None).await.unwrap().is_some() {
                        expected -= i64::from(quantity);
                    }
                }
                _ => {
                    transfer(&mut tx, some, Some(to)).await.unwrap();
                }
            }
            if step % 100 == 0 {
                let mut there = 0;
                for place in places {
                    there += count(&mut tx, place, APPLE).await;
                }
                assert_eq!(there, expected, "after {step} moves");
            }
        }
    })
    .await;
}

/// Eight at once pass apples and hammers to each other: nobody blocks anybody, nothing is lost.
#[tokio::test(flavor = "multi_thread")]
async fn many_can_move_goods_at_once() {
    on_new_database("crowd", BEFORE, |pool| async move {
        let passing = (0..8).map(|i| {
            let pool = pool.clone();
            tokio::spawn(async move {
                for step in 0..60 {
                    let (from, to) = if (i + step) % 2 == 0 { (AUDE, REMI) } else { (REMI, AUDE) };
                    let item = if step % 3 == 0 { HAMMER } else { APPLE };
                    let goods = Goods::Some { from, item, quantity: 1 + step % 5, least: 0.0 };
                    let mut tx = pool.begin().await.unwrap();
                    transfer(&mut tx, goods, Some(to)).await.unwrap();
                    tx.commit().await.unwrap();
                }
            })
        });
        for one in passing.collect::<Vec<_>>() {
            one.await.unwrap();
        }
        let mut db = pool.acquire().await.unwrap();
        let apples = count(&mut db, AUDE, APPLE).await + count(&mut db, REMI, APPLE).await;
        let hammers = count(&mut db, AUDE, HAMMER).await + count(&mut db, REMI, HAMMER).await;
        assert_eq!((apples, hammers), (181, 2));
        // No two piles alike at the same place: two qualities, two people, two hammers.
        assert!(piles(&pool).await <= 6);
    })
    .await;
}

/// A hammer keeps its history, wears out in the hand of someone, and leaves it with its owner.
#[tokio::test]
async fn an_object_has_a_history() {
    on_new_database("object", BEFORE, |pool| async move {
        let mut db = pool.acquire().await.unwrap();
        let parts = vec![Part { item: APPLE, quality: 64.0 }];
        let made = Made { maker: (8, "Remi B".into()), parts, masterwork: true };
        let new = Goods::New { item: HAMMER, pile: Pile::fresh(1, 90.0), made: Some(&made) };
        transfer(&mut db, new, Some(AUDE)).await.unwrap();
        let hammers = tools(&mut db, 7, HAMMER).await.unwrap();
        assert_eq!(hammers.len(), 3);
        let best = hammers[2];
        assert_eq!((best.quality, best.condition, best.holder), (90.0, 100.0, None));

        equip(&mut db, 7, MainHand, Some(hammers[0].id), false).await.unwrap();
        equip(&mut db, 8, MainHand, Some(best.id), true).await.unwrap();
        // One hand holds one object, and an object is in one hand.
        equip(&mut db, 7, MainHand, Some(hammers[1].id), true).await.unwrap();
        let holders = |tools: Vec<shared::goods::Tool>| -> Vec<_> {
            tools.iter().map(|tool| (tool.holder, tool.chosen)).collect()
        };
        let now = holders(tools(&mut db, 7, HAMMER).await.unwrap());
        assert_eq!(now, [(None, false), (Some(7), true), (Some(8), true)]);

        // Ten hours: 1.7 points, less for a good one. The others are as they were.
        wear_out(&mut db, &[(best.id, 10.0)]).await.unwrap();
        let has = inventory(&mut db, 7).await.unwrap();
        let worn = has.iter().find(|item| item.instance_id == best.id).unwrap();
        assert!((worn.condition - 98.98).abs() < 0.001, "{}", worn.condition);
        assert_eq!(worn.maker.as_deref(), Some("Remi B"));
        assert_eq!((&worn.made_of[..], worn.masterwork), (&[(APPLE, 64.0)][..], true));
        assert_eq!(worn.worn, Some((8, MainHand)));
        assert_eq!(has.iter().filter(|item| item.condition < 100.0).count(), 1);

        // Its maker dies: the name stays. It goes elsewhere: nobody has it in hand.
        sqlx::query("UPDATE resources.item_instances SET maker_id = NULL").execute(&pool).await.unwrap();
        transfer(&mut db, Goods::All { from: AUDE }, Some(REMI)).await.unwrap();
        let has = inventory(&mut db, 8).await.unwrap();
        let there = has.iter().find(|item| item.instance_id == best.id).unwrap();
        assert_eq!((there.maker.as_deref(), there.worn), (Some("Remi B"), None));
    })
    .await;
}

/// Materials under the quality asked for are neither counted nor taken.
#[tokio::test]
async fn an_order_may_ask_for_good_materials() {
    on_new_database("least", BEFORE, |pool| async move {
        let mut db = pool.acquire().await.unwrap();
        for (least, count) in [(0.0, 181), (55.0, 180), (75.0, 0)] {
            let there = stock(&mut db, AUDE, least).await.unwrap();
            assert_eq!(there.get(&APPLE).copied().unwrap_or(0), count);
        }
        let asked = Goods::Some { from: AUDE, item: APPLE, quantity: 180, least: 55.0 };
        assert_eq!(transfer(&mut db, asked, None).await.unwrap(), Some(64.0));
        assert_eq!(count(&mut db, AUDE, APPLE).await, 1);
    })
    .await;
}
