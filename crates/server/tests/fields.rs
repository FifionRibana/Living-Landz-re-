//! What the server reads and writes of the fields, on a real database: see `common`.

mod common;

use common::on_new_database;
use server::database::tables::{BuildingsTable, hold_field, load_fields, save_field};
use shared::farming::{Climate, Field, FieldState, ORDINARY_WATER, Plant};
use shared::grid::GridCell;
use shared::{BuildingBaseData, BuildingData, BuildingTypeEnum, GameState, TerrainChunkId};

/// Written as game-seed does.
const CROPS: &str = r#"
    INSERT INTO resources.items (id, slug, name, item_type_id, description) VALUES (4, 'wheat', 'Wheat', 1, '');
    INSERT INTO farming.crops (id, slug, kind, item_id, params) VALUES
    (1, 'wheat', 'cereal', 4, '{"temp_min": 3, "temp_best": 14, "frost_kills_below": -12, "water": "any",
        "yield": 180, "soil_cost": 8, "ripe": "c0a66b", "flower": null, "row_m": 0.9, "pattern": "plein",
        "height_m": 1.1, "work_h": 10}'),
    (51, 'apple', 'orchard', 4, '{"tree_type_id": 101, "temp_min": 5, "temp_max": 13, "months": [9, 10],
        "yield": 190, "spacing_m": 6.5}');"#;

const TYPES: &str =
    "INSERT INTO resources.item_types (id, name) VALUES (1, 'Resource') ON CONFLICT DO NOTHING;";

fn field(q: i32, crop: Option<i16>) -> Field {
    Field {
        cell: GridCell { q, r: -2 },
        chunk: TerrainChunkId { x: 3, y: -1 },
        crop,
        farm: None,
        row_angle: 179,
        state: FieldState::Sown,
        growth: 0.25,
        care: 0.5,
        fertility: 70.1,
        waiting_days: 0.0,
        age_days: 0.0,
        rotation: vec![1, 0],
        computed_at: 1_800_000_000.5,
    }
}

#[tokio::test]
async fn a_field_is_read_as_it_was_written_and_grows() {
    on_new_database("fields", TYPES, |pool| async move {
        sqlx::raw_sql(CROPS).execute(&pool).await.unwrap();
        let mut game = GameState::new(pool.clone());
        game.initialize_caches().await.unwrap();
        let mut db = pool.acquire().await.unwrap();
        let (mut wheat, rest) = (field(4, Some(1)), field(5, None));
        for one in [&wheat, &rest] {
            save_field(&mut db, one).await.unwrap();
        }
        assert_eq!(load_fields(&mut db, wheat.chunk).await.unwrap(), [wheat.clone(), rest.clone()]);
        assert!(load_fields(&mut db, TerrainChunkId { x: 0, y: 0 }).await.unwrap().is_empty());

        // Two weeks of the end of July: it is ripe, and waits.
        let plant = game.farming.plant(1);
        assert!(matches!(plant, Some(Plant::Crop(crop)) if crop.item == 4));
        assert!(matches!(game.farming.plant(51), Some(Plant::Orchard(_))));
        assert!(game.farming.plant(0).is_none());
        let climate = Climate { mean: 10.0, water: ORDINARY_WATER, today: 210.0, speed: 1.0 };
        wheat.pass(plant, &climate, 14.0);
        assert!(wheat.growth == 1.0 && wheat.waiting_days > 5.0, "{wheat:?}");
        save_field(&mut db, &wheat).await.unwrap();
        assert_eq!(hold_field(&mut db, wheat.cell).await.unwrap(), Some(wheat));
        assert_eq!(hold_field(&mut db, GridCell { q: 9, r: 9 }).await.unwrap(), None);

        // The base refuses what makes no sense.
        for wrong in [Field { row_angle: 180, ..rest.clone() }, Field { crop: Some(7), ..rest }] {
            assert!(save_field(&mut db, &wrong).await.is_err());
        }
    })
    .await;
}

#[tokio::test]
async fn a_cell_carries_a_field_or_a_building() {
    on_new_database("land", TYPES, |pool| async move {
        sqlx::raw_sql(CROPS).execute(&pool).await.unwrap();
        // The types and the categories come from game-seed.
        sqlx::raw_sql("ALTER TABLE buildings.buildings_base DROP CONSTRAINT IF EXISTS buildings_base_category_id_fkey,
            DROP CONSTRAINT IF EXISTS buildings_base_building_type_id_fkey").execute(&pool).await.unwrap();
        let mut db = pool.acquire().await.unwrap();
        let mut wheat = field(4, Some(1));
        save_field(&mut db, &wheat).await.unwrap();
        let farm = BuildingData {
            base_data: BuildingBaseData {
                id: 12,
                category: BuildingTypeEnum::Ferme.category(),
                building_type_id: BuildingTypeEnum::Ferme.to_id(),
                chunk: wheat.chunk,
                cell: wheat.cell,
                place: None,
                tiers: [None; 3],
                worked: false,
                created_at: 0,
                quality: 50.0,
                condition: 100.0,
                lost: 0,
            },
        };
        let refused = BuildingsTable::insert(&mut db, &farm, true).await.unwrap_err();
        assert!(refused.contains("champ"), "{refused}");
        // Given back to the grass, it keeps its soil and lets anything be built.
        wheat.leave();
        save_field(&mut db, &wheat).await.unwrap();
        BuildingsTable::insert(&mut db, &farm, true).await.unwrap();
        assert_eq!(hold_field(&mut db, wheat.cell).await.unwrap().unwrap().fertility, 70.1);
    })
    .await;
}
