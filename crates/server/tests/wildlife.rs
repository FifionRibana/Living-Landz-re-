//! The zones of the wild animals, on a real database: see `common`.

mod common;

use std::path::Path;

use bevy::math::Vec2;
use common::on_new_database;
use server::wildlife::open_zone;
use server::world::resources::{WorldGlobalState, YmirMap};
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::GameState;
use shared::wildlife::Zone;

/// Written as game-seed does.
const SPECIES: &str = r#"
    INSERT INTO wildlife.species (id, slug, params) VALUES
    (1, 'wolf', '{"diet": "meat", "temp_min_c": -20, "temp_max_c": 16,
        "biomes": {"Taiga": 3, "TemperateRainForest": 2, "Tundra": 2, "Grassland": 1, "TropicalDeciduousForest": 1}}'),
    (4, 'redDeer', '{"diet": "leaves", "temp_min_c": -8, "temp_max_c": 18, "group": [4, 14],
        "biomes": {"TemperateRainForest": 3, "TropicalDeciduousForest": 3, "Grassland": 1.5, "Taiga": 1}}');"#;

fn world() -> WorldGlobalState {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extract_64.ymir");
    let map = YmirMap::load_dir(&dir).unwrap();
    let (mut world, _) = build_ymir_globals("extract", &map, setup_grid_config(), Vec2::ONE);
    // A mild forest everywhere, whatever the extract holds.
    world.ymir_biome_ids.as_mut().unwrap().fill(8);
    world.temperature = None;
    world
}

#[tokio::test]
async fn a_zone_counts_its_days_when_it_opens() {
    on_new_database("wildlife", "", |pool| async move {
        sqlx::raw_sql(SPECIES).execute(&pool).await.unwrap();
        let mut game = GameState::new(pool.clone());
        game.initialize_caches().await.unwrap();
        assert_eq!(game.species.iter().map(|one| one.slug.as_str()).collect::<Vec<_>>(), ["wolf", "redDeer"]);
        let world = world();
        let zone = Zone { x: 0, y: 0 };
        let mut db = pool.acquire().await.unwrap();

        // Never seen: as many as the land feeds, and nothing changes in the same day.
        let first = open_zone(&mut db, &world, &game.species, zone, 1.0).await.unwrap();
        // The whole forest, and the few cells whose centre is off the map.
        assert!((36.0..=40.8).contains(&first[1]), "{first:?}");
        assert_eq!(open_zone(&mut db, &world, &game.species, zone, 1.0).await.unwrap(), first);

        // Hunted out, it waits for those of the neighbours.
        let long_ago = "UPDATE wildlife.populations SET count = 0, computed_on = current_date - 10";
        sqlx::raw_sql(long_ago).execute(&pool).await.unwrap();
        let ten_days = open_zone(&mut db, &world, &game.species, zone, 1.0).await.unwrap();
        assert!((0.5..5.0).contains(&ten_days[1]), "{ten_days:?}");
        assert_eq!(open_zone(&mut db, &world, &game.species, zone, 1.0).await.unwrap(), ten_days);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM wildlife.populations WHERE computed_on = current_date")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 2);

        // A longer time brings more, and the speed of the tests makes it longer.
        sqlx::raw_sql(long_ago).execute(&pool).await.unwrap();
        let faster = open_zone(&mut db, &world, &game.species, zone, 6.0).await.unwrap();
        assert!(faster[1] > ten_days[1] * 3.0, "{faster:?}");

        // Fields over half of the zone next door leave half of the animals; the same, given back
        // to the grass, take nothing.
        let sow = "INSERT INTO farming.fields (cell_q, cell_r, chunk_x, chunk_y, row_angle, fertility, rotation)
            SELECT q, row - (q >> 1), 0, 0, 0, 50, $1::smallint[]
            FROM generate_series(24, 47) q, generate_series($2::int, $2::int + 11) row";
        for (rotation, row) in [(vec![0i16], 0), (vec![], 12)] {
            sqlx::query(sow).bind(rotation).bind(row).execute(&pool).await.unwrap();
        }
        let farmed = open_zone(&mut db, &world, &game.species, Zone { x: 1, y: 0 }, 1.0).await.unwrap();
        assert!((farmed[1] / 40.8 - 0.5).abs() < 0.05, "{farmed:?}");

        // Off the map, nobody.
        let nobody = open_zone(&mut db, &world, &game.species, Zone { x: -3, y: 0 }, 1.0).await.unwrap();
        assert_eq!(nobody, [0.0, 0.0]);
    })
    .await;
}
