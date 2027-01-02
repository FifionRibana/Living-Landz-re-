//! Two domains on the map of the fixture, for the tests of the parcels.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use bevy::math::Vec2;
use server::action_processor::ActionProcessor;
use server::database::client::DatabaseTables;
use server::dev::DevConfig;
use server::networking::server::bridge::{NetworkBridge, create_bridge};
use server::world::resources::YmirMap;
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::GameState;
use shared::grid::GridCell;
use sqlx::PgPool;

/// Ana leads the domain 1, Bo the domain 2. Cleo is a surveyor, Dan and Eli help.
pub const PLAYER: u64 = 5;
pub const OTHER: u64 = 6;
pub const LORD: u64 = 1;
pub const CLEO: u64 = 3;
pub const DAN: u64 = 4;
pub const ELI: u64 = 5;
/// The seed of a parcel with this secret, on the map of the fixture.
pub const HOME: GridCell = GridCell { q: 19, r: 10 };
pub const LAND: &str = "
    UPDATE organizations.parcel_secret SET value = 12345;
    ALTER TABLE buildings.buildings_base DROP CONSTRAINT IF EXISTS buildings_base_category_id_fkey,
        DROP CONSTRAINT IF EXISTS buildings_base_building_type_id_fkey;
    INSERT INTO game.languages (id, name, code) VALUES (1, 'French', 'fr') ON CONFLICT DO NOTHING;
    INSERT INTO units.professions (id, slug, name) VALUES (0, 'unknown', 'Unknown') ON CONFLICT DO NOTHING;
    INSERT INTO game.players (id, family_name, language_id, origin_location) VALUES (5, 'A', 1, ''), (6, 'B', 1, '');
    INSERT INTO units.units (id, player_id, is_lord, first_name, last_name, current_cell_q, current_cell_r,
        current_chunk_x, current_chunk_y, profession_id, born_at, slot_type, slot_index)
    SELECT id, player, player IS NOT NULL, name, 'Ormes', q, 10, 0, 0, 0, now() - interval '500 days', kind, slot
    FROM (VALUES (1, 5, 'Ana', 19, NULL, NULL), (2, 6, 'Bo', 300, NULL, NULL), (3, NULL, 'Cleo', 19, 'interior', 1),
                 (4, NULL, 'Dan', 19, 'interior', 2), (5, NULL, 'Eli', 19, NULL, NULL))
         AS t (id, player, name, q, kind, slot);
    INSERT INTO units.unit_base_stats (unit_id, vigor, dexterity, perception, mind, will, presence)
    SELECT id, 13, 13, 12, 11, 13, 11 FROM units.units;
    INSERT INTO units.unit_derived_stats (unit_id) SELECT id FROM units.units;
    UPDATE units.skills SET stats = '{perception,mind}' WHERE slug = 'surveying';
    INSERT INTO units.unit_skills (unit_id, skill_id, hours, best_hours)
    SELECT 3, id, 2000, 2000 FROM units.skills WHERE slug = 'surveying';
    INSERT INTO organizations.organization_types (id, name, category) VALUES (1, 'Hamlet', 'territorial')
    ON CONFLICT DO NOTHING;
    INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id, population, created_at,
        headquarters_cell_q, headquarters_cell_r)
    VALUES (1, 'Les Ormes', 1, 1, 59, now() - interval '20 days', 19, 10), (2, 'Bois-Clair', 1, 2, 9, now(), 300, 0);
    INSERT INTO organizations.members (organization_id, unit_id) VALUES (1, 3), (1, 4), (1, 5);
    INSERT INTO resources.item_types (id, name) VALUES (1, 'Thing') ON CONFLICT DO NOTHING;
    INSERT INTO resources.items (id, slug, name, item_type_id, description) VALUES (4, 'bread', 'Bread', 1, '');
    INSERT INTO units.needs (id, slug, name, weight, expected_from) VALUES (1, 'food', 'Food', 3, 0) ON CONFLICT DO NOTHING;
    INSERT INTO resources.item_needs (item_id, need_id, amount, food_group)
    SELECT 4, id, 1, 'cereals' FROM units.needs WHERE slug = 'food';
    INSERT INTO resources.item_instances (item_id, quantity, quality, owner_unit_id) VALUES (4, 100, 60, 1);
    INSERT INTO buildings.buildings_base (id, building_type_id, category_id, chunk_x, chunk_y, cell_q, cell_r, created_at)
    SELECT 10 + q, 1310, 1, 0, 0, 19 + q % 3, 10 + q / 3, 0 FROM generate_series(0, 6) q;";

pub async fn people(pool: &PgPool) -> (ActionProcessor, NetworkBridge) {
    let (bridge, sender, _) = create_bridge();
    let mut game = GameState::new(pool.clone());
    game.initialize_caches().await.unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extract_64.ymir");
    let (world, _) = build_ymir_globals("extract", &YmirMap::load_dir(&dir).unwrap(), setup_grid_config(), Vec2::ONE);
    let people = ActionProcessor::new(
        Arc::new(DatabaseTables::new(pool.clone())),
        Arc::new(game),
        Arc::new(setup_grid_config()),
        Arc::new(DevConfig::from_env()),
        Arc::new(sender),
        "extract".into(),
        Arc::new(world),
    );
    (people, bridge)
}

pub async fn run(pool: &PgPool, sql: &str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

pub async fn number(pool: &PgPool, sql: &str) -> f64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

pub async fn land(pool: &PgPool, domain: i64) -> HashSet<GridCell> {
    let cells: Vec<(i32, i32)> =
        sqlx::query_as("SELECT cell_q, cell_r FROM organizations.territory_cells WHERE organization_id = $1")
            .bind(domain)
            .fetch_all(pool)
            .await
            .unwrap();
    cells.into_iter().map(|(q, r)| GridCell { q, r }).collect()
}
pub const LATER: &str = "UPDATE organizations.surveys SET next_at = next_at - interval '60 days' WHERE outcome IS NULL";
