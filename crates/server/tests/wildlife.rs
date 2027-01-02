//! The zones of the wild animals, on a real database: see `common`.

mod common;

use std::path::Path;
use std::sync::Arc;

use bevy::math::Vec2;
use common::on_new_database;
use server::database::tables::{eat, load_flocks, outsiders, save_raid};
use server::dev::DevConfig;
use server::networking::server::bridge::{BridgeEvent, NetworkBridge, create_bridge};
use server::wildlife::{Keeper, open_zone};
use server::world::resources::{WorldGlobalState, YmirMap};
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::{BuildingTypeEnum, GameState};
use shared::grid::GridCell;
use shared::wildlife::{Avoided, FlockView, Ground, Guard, Herd, Raid, Zone};

/// Written as game-seed does.
const SPECIES: &str = r#"
    INSERT INTO wildlife.species (id, slug, params) VALUES
    (1, 'wolf', '{"diet": "meat", "temp_min_c": -20, "temp_max_c": 16,
        "group": [3, 8], "senses": 5, "temper": "pack", "active": "night", "minutes_per_cell": 6,
        "biomes": {"Taiga": 3, "TemperateRainForest": 2, "Tundra": 2, "Grassland": 1, "TropicalDeciduousForest": 1}}'),
    (4, 'redDeer', '{"diet": "leaves", "temp_min_c": -8, "temp_max_c": 18,
        "group": [4, 14], "senses": 6, "temper": "shy", "active": "dusk", "minutes_per_cell": 8,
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

const WHEAT: &str = r#"
    INSERT INTO resources.item_types (id, name) VALUES (1, 'Resource') ON CONFLICT DO NOTHING;
    INSERT INTO resources.items (id, slug, name, item_type_id, description) VALUES (4, 'wheat', 'Wheat', 1, '');
    INSERT INTO farming.crops (id, slug, kind, item_id, params) VALUES
    (1, 'wheat', 'cereal', 4, '{"temp_min": 3, "temp_best": 14, "frost_kills_below": -99, "water": "any",
        "yield": 180, "soil_cost": 8, "ripe": "c0a66b", "flower": null, "row_m": 0.9, "pattern": "plein",
        "height_m": 1.1, "work_h": 10}');
    INSERT INTO farming.fields (cell_q, cell_r, chunk_x, chunk_y, crop_id, row_angle, state, growth, fertility)
    VALUES (15, 5, 0, 0, 1, 0, 'sown', 1, 50);"#;

/// Only the cell matters here.
const SOMEONE: &str = "
    INSERT INTO units.professions (id, slug, name) VALUES (0, 'unknown', 'Unknown') ON CONFLICT DO NOTHING;
    INSERT INTO units.units (id, first_name, last_name, current_cell_q, current_cell_r, current_chunk_x, current_chunk_y, born_at)
    VALUES (1, 'Ana', 'Ormes', 14, 5, 0, 0, now());";

async fn keeper(pool: &sqlx::PgPool) -> Keeper {
    keeper_and_bridge(pool).await.0
}

async fn keeper_and_bridge(pool: &sqlx::PgPool) -> (Keeper, NetworkBridge) {
    let (bridge, sender, _) = create_bridge();
    let mut game = GameState::new(pool.clone());
    game.initialize_caches().await.unwrap();
    let dev = Arc::new(DevConfig::from_env());
    (Keeper::new(pool.clone(), Arc::new(world()), Arc::new(game), dev, Arc::new(sender), Arc::default()).await.unwrap(), bridge)
}

/// What is written of the herds, in a known order.
fn written(herds: &[Herd]) -> Vec<String> {
    let mut all: Vec<String> = herds
        .iter()
        .map(|h| format!("{} {} {:?} {:?} {:.6} {:?} {:?}", h.species, h.count, h.cell, h.den, h.hunger, h.trace, h.avoids))
        .collect();
    all.sort();
    all
}

#[tokio::test]
async fn herds_wake_near_people_and_come_back_after_a_restart() {
    on_new_database("herds", "", |pool| async move {
        sqlx::raw_sql(SPECIES).execute(&pool).await.unwrap();
        let first = keeper(&pool).await;
        // Nobody: everything sleeps.
        assert!(!first.look().await.unwrap());
        assert!(first.wilds.lock().await.herds.is_empty());

        sqlx::raw_sql(SOMEONE).execute(&pool).await.unwrap();
        assert!(first.look().await.unwrap());
        assert!(!first.look().await.unwrap(), "nothing new");
        let before = {
            let mut wilds = first.wilds.lock().await;
            let home = Zone::of(GridCell { q: 14, r: 5 });
            assert!(wilds.zones.contains_key(&home));
            let deer: u32 =
                wilds.herds.iter().filter(|h| h.species == 4 && h.home() == home).map(|h| u32::from(h.count)).sum();
            let total = wilds.zones[&home][1];
            assert!(f64::from(deer) <= total + 1.0 && f64::from(deer) > total - 4.0, "{deer} {total}");
            wilds.herds[0].trace = vec![GridCell { q: 3, r: -1 }, GridCell { q: 3, r: 0 }];
            wilds.herds[0].avoids = vec![Avoided { q: 5, r: 6, until: 2e9 }];
            wilds.herds[0].hunger = 0.625;
            written(&wilds.herds)
        };
        first.write().await.unwrap();
        let counted: f64 = sqlx::query_scalar("SELECT sum(count) FROM wildlife.populations").fetch_one(&pool).await.unwrap();

        // The same herds after a restart, and not one more animal.
        let second = keeper(&pool).await;
        assert!(second.look().await.unwrap());
        assert_eq!(written(&second.wilds.lock().await.herds), before);
        let again: f64 = sqlx::query_scalar("SELECT sum(count) FROM wildlife.populations").fetch_one(&pool).await.unwrap();
        assert!((again - counted).abs() < 1e-9);

        // A day more where the herds walk.
        second.grow(1).await.unwrap();

        // Ripe wheat is seen among the trees.
        sqlx::raw_sql(WHEAT).execute(&pool).await.unwrap();
        let third = keeper(&pool).await;
        third.look().await.unwrap();
        let third = &third;
        let ground = |q| async move { third.wilds.lock().await.ground(GridCell { q, r: 5 }) };
        assert_eq!((ground(15).await, ground(16).await), (Ground::RipeField, Ground::Forest));

        // They leave: the herds go back to the numbers.
        sqlx::raw_sql("DELETE FROM units.units").execute(&pool).await.unwrap();
        assert!(second.look().await.unwrap());
        assert!(second.wilds.lock().await.herds.is_empty());
        let herds: i64 = sqlx::query_scalar("SELECT count(*) FROM wildlife.herds").fetch_one(&pool).await.unwrap();
        assert_eq!(herds, 0);
    })
    .await;
}

/// A lord without a domain, then the same with a hunter far from them.
const PLAYERS: &str = "
    INSERT INTO units.professions (id, slug, name) VALUES (0, 'unknown', 'Unknown'), (8, 'hunter', 'Hunter')
    ON CONFLICT DO NOTHING;
    INSERT INTO game.languages (id, name, code) VALUES (1, 'French', 'fr') ON CONFLICT DO NOTHING;
    INSERT INTO game.players (id, family_name, language_id, origin_location) VALUES (5, 'Ormes', 1, ''), (6, 'Aulne', 1, '');
    INSERT INTO units.units (id, player_id, is_lord, first_name, last_name, current_cell_q, current_cell_r,
        current_chunk_x, current_chunk_y, profession_id, born_at)
    VALUES (1, 5, true, 'Ana', 'Ormes', 14, 5, 0, 0, 0, now()), (2, 6, true, 'Bo', 'Aulne', 400, 0, 0, 0, 0, now()),
        (3, NULL, false, 'Cleo', 'Aulne', 14, 5, 0, 0, 8, now());";

#[tokio::test]
async fn players_are_told_what_their_people_see() {
    on_new_database("sight", "", |pool| async move {
        sqlx::raw_sql(SPECIES).execute(&pool).await.unwrap();
        sqlx::raw_sql(PLAYERS).execute(&pool).await.unwrap();
        let (keeper, bridge) = keeper_and_bridge(&pool).await;
        keeper.look().await.unwrap();
        // A herd beside the first lord, that came from the south.
        let (near, before) = (GridCell { q: 15, r: 5 }, GridCell { q: 15, r: 4 });
        {
            let mut wilds = keeper.wilds.lock().await;
            wilds.herds.retain(|herd| herd.species == 4);
            wilds.herds.truncate(1);
            (wilds.herds[0].cell, wilds.herds[0].trace) = (near, vec![before]);
        }
        let told = || {
            let events = bridge.drain().into_iter();
            events
                .map(|event| match event {
                    BridgeEvent::SendWildlife { player_id, seen } => (player_id, seen),
                    _ => panic!("another message"),
                })
                .collect::<Vec<_>>()
        };
        keeper.watch(5).await;
        keeper.watch(6).await;
        let first = told();
        assert_eq!(first.len(), 1, "the second lord sees nothing");
        assert_eq!((first[0].0, first[0].1.herds.len(), first[0].1.herds[0].cell), (5, 1, near));
        assert!(first[0].1.tracks.is_empty(), "no hunter");
        keeper.show().await;
        assert!(told().is_empty(), "nothing new");

        // The hunter joins the domain of the second lord, and reads the tracks for them.
        sqlx::raw_sql(
            "INSERT INTO organizations.organization_types (id, name, category) VALUES (1, 'Hamlet', 'territorial') ON CONFLICT DO NOTHING;
             INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id) VALUES (1, 'B', 1, 2);
             INSERT INTO organizations.members (organization_id, unit_id) VALUES (1, 3);",
        )
        .execute(&pool)
        .await
        .unwrap();
        keeper.open_eyes().await.unwrap();
        keeper.show().await;
        let hunter = told();
        assert_eq!((hunter.len(), hunter[0].0, hunter[0].1.herds.len()), (1, 6, 1));
        assert_eq!(hunter[0].1.tracks[0].steps[0].0, before);

        // Gone out of sight, it is taken back from both. Those who left are told nothing.
        keeper.wilds.lock().await.herds[0].cell = GridCell { q: 40, r: 5 };
        keeper.leave(6).await;
        keeper.show().await;
        let last = told();
        assert_eq!((last.len(), last[0].0, last[0].1.herds.len()), (1, 5, 0));
    })
    .await;
}

/// `cargo test --release -p server --test wildlife measure -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn measure_what_the_database_costs() {
    on_new_database("herds_cost", "", |pool| async move {
        sqlx::raw_sql(SPECIES).execute(&pool).await.unwrap();
        let mut keeper = keeper(&pool).await;
        // The extract, stretched over some two hundred zones, each with a domain.
        let mut world = world();
        world.map_size = Vec2::splat(20_000.0);
        keeper.world = Arc::new(world);
        sqlx::raw_sql(
            "ALTER TABLE organizations.territory_cells DROP CONSTRAINT IF EXISTS territory_cells_organization_id_fkey;
             INSERT INTO organizations.territory_cells (organization_id, cell_q, cell_r)
             SELECT x * 14 + y, x * 24 + 12 + i % 7, y * 24 + 12 + i / 7 - ((x * 24 + 12 + i % 7) >> 1)
             FROM generate_series(0, 13) x, generate_series(0, 13) y, generate_series(0, 48) i;",
        )
        .execute(&pool)
        .await
        .unwrap();
        let time = std::time::Instant::now;
        let started = time();
        keeper.look().await.unwrap();
        println!("{} zones woken in {:?}", keeper.wilds.lock().await.zones.len(), started.elapsed());
        let started = time();
        keeper.look().await.unwrap();
        println!("a look: {:?}", started.elapsed());
        let started = time();
        keeper.write().await.unwrap();
        println!("{} herds written in {:?}", keeper.wilds.lock().await.herds.len(), started.elapsed());
        let started = time();
        keeper.grow(1).await.unwrap();
        println!("a day: {:?}", started.elapsed());
    })
    .await;
}

/// The types and the categories of the buildings come from game-seed.
const SHEEPFOLD: &str = "
    ALTER TABLE buildings.buildings_base DROP CONSTRAINT IF EXISTS buildings_base_category_id_fkey,
        DROP CONSTRAINT IF EXISTS buildings_base_building_type_id_fkey;
    INSERT INTO organizations.organization_types (id, name, category) VALUES (1, 'Hamlet', 'territorial') ON CONFLICT DO NOTHING;
    INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id) VALUES (1, 'A', 1, 1);
    INSERT INTO organizations.members (organization_id, unit_id) VALUES (1, 3);
    INSERT INTO organizations.territory_cells (organization_id, cell_q, cell_r) VALUES (1, 15, 6);
    INSERT INTO buildings.buildings_base (id, building_type_id, category_id, chunk_x, chunk_y, cell_q, cell_r, created_at)
    VALUES (7, $KIND, 1, 0, 0, 15, 6, 0);";

#[tokio::test]
async fn a_flock_is_watched_robbed_and_told_about_once_a_night() {
    on_new_database("flocks", "", |pool| async move {
        sqlx::raw_sql(SPECIES).execute(&pool).await.unwrap();
        sqlx::raw_sql(PLAYERS).execute(&pool).await.unwrap();
        let kind = BuildingTypeEnum::Bergerie.to_id().to_string();
        sqlx::raw_sql(&SHEEPFOLD.replace("$KIND", &kind)).execute(&pool).await.unwrap();
        let (building, owner, view) = flock(&pool, &[5]).await;
        assert_eq!((building, owner, view.cell, view.count), (7, Some(5), GridCell { q: 15, r: 6 }, 40));
        assert!(!view.shepherd && !view.fenced && !view.alone && view.raid.is_none());

        // Someone of the domain goes there.
        sqlx::raw_sql("UPDATE units.units SET current_cell_q = 15, current_cell_r = 6 WHERE id = 3").execute(&pool).await.unwrap();
        assert!(flock(&pool, &[5]).await.2.shepherd);
        // Inside, nobody meets a wolf; the lord, on the grass, may.
        let outside: Vec<u64> = outsiders(&pool).await.unwrap().iter().map(|one| one.id).collect();
        assert_eq!(outside, [1, 2]);

        // Twice in a night, then the next one.
        let at = seconds() - 86_400.0;
        let raid = |taken, at| Raid { species: 1, guard: Guard::Fence, taken, at };
        for raid in [raid(2, at), raid(3, at + 1.0), raid(1, at + 86_400.0)] {
            save_raid(&pool, 7, &raid).await.unwrap();
        }
        let nights: Vec<i16> =
            sqlx::query_scalar("SELECT taken FROM wildlife.raids ORDER BY night").fetch_all(&pool).await.unwrap();
        assert_eq!(nights, [5, 1]);
        let (_, _, view) = flock(&pool, &[5]).await;
        assert_eq!((view.count, view.raid.unwrap().taken, view.raid.unwrap().guard), (34, 1, Guard::Fence));

        // Away for more than three days; not while they are here.
        sqlx::raw_sql("UPDATE game.players SET last_login_at = now() - interval '4 days'").execute(&pool).await.unwrap();
        assert!(flock(&pool, &[]).await.2.alone && !flock(&pool, &[5]).await.2.alone);

        // What is eaten adds up, and only where something grows.
        sqlx::raw_sql(WHEAT).execute(&pool).await.unwrap();
        let wheat = GridCell { q: 15, r: 5 };
        eat(&pool, &[(wheat, 0.25), (GridCell { q: 1, r: 1 }, 0.5)]).await.unwrap();
        let fields = eat(&pool, &[(wheat, 0.5)]).await.unwrap();
        assert_eq!((fields.len(), fields[0].eaten), (1, 0.75));

        // The building gone, its animals are too.
        sqlx::raw_sql("DELETE FROM buildings.buildings_base").execute(&pool).await.unwrap();
        assert!(load_flocks(&pool, &[]).await.unwrap().is_empty());
    })
    .await;
}

async fn flock(pool: &sqlx::PgPool, here: &[u64]) -> (u64, Option<u64>, FlockView) {
    load_flocks(pool, here).await.unwrap().remove(0)
}

fn seconds() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
}
