//! A database of its own for a test, with the schema of the game. It never touches another one.

#[allow(dead_code)]
pub mod hamlet;

use sqlx::{Connection, Executor, PgConnection, PgPool};

const SCHEMA: &str = include_str!("../../../../migrations/001_initial_schema.up.sql");
const SEED_TABLES: &str = include_str!("../../../../tools/game_seed/migration_seed_tables.sql");
/// The migrations after the schema, in the order of their pull requests.
const MIGRATIONS: [&str; 9] = [
    include_str!("../../../../migrations/20261230_repair_organization_triggers.sql"),
    include_str!("../../../../migrations/20261230_tree_species.sql"),
    include_str!("../../../../migrations/20261231_forest_on_cells.sql"),
    include_str!("../../../../migrations/20261231_people.sql"),
    include_str!("../../../../migrations/20261231_people_needs.sql"),
    include_str!("../../../../migrations/20261231_people_character.sql"),
    include_str!("../../../../migrations/20261231_people_families.sql"),
    include_str!("../../../../migrations/20261231_building_cells.sql"),
    include_str!("../../../../migrations/20261231_building_tiers.sql"),
];

const PILES: &str = include_str!("../../../../migrations/20261231_goods_piles.sql");

const OBJECTS: &str = include_str!("../../../../migrations/20261231_objects_at_work.sql");

const FRESHNESS: &str = include_str!("../../../../migrations/20261231_freshness.sql");

const REPAIRS: &str = include_str!("../../../../migrations/20261231_repair_and_upkeep.sql");

const FIELDS: &str = include_str!("../../../../migrations/20261231_fields.sql");

const FARM_WORK: &str = include_str!("../../../../migrations/20261231_farm_work.sql");

const WILDLIFE: &str = include_str!("../../../../migrations/20261231_wildlife.sql");

const DEEDS: &str = include_str!("../../../../migrations/20270102_wildlife_deeds.sql");

const COMBAT: &str = include_str!("../../../../migrations/20270103_combat.sql");

const DUELS: &str = include_str!("../../../../migrations/20270104_duels.sql");

const GROUPS: &str = include_str!("../../../../migrations/20270105_groups.sql");

const PARCELS: &str = include_str!("../../../../migrations/20270106_parcels.sql");

const SURVEYS: &str = include_str!("../../../../migrations/20270107_surveys.sql");
const RANKS: &str = include_str!("../../../../migrations/20270108_ranks.sql");

/// Runs a test on a new database, filled by `before` as it was before the piles, and drops it
/// afterwards. `TEST_DATABASE_URL` says where to make
/// it, with the right to do so: `postgres://postgres:…@localhost/postgres`. Without it, nothing
/// is tested.
pub async fn on_new_database<F: Future<Output = ()> + Send + 'static>(
    name: &str,
    before: &'static str,
    test: impl FnOnce(PgPool) -> F + Send + 'static,
) {
    let Ok(server) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL is not set: {name} is not tested");
        return;
    };
    let name = format!("ll_test_{name}_{}", std::process::id());
    let mut admin = PgConnection::connect(&server).await.unwrap();
    admin.execute(format!("CREATE DATABASE {name}").as_str()).await.unwrap();
    let (base, _) = server.rsplit_once('/').unwrap();
    let pool = PgPool::connect(&format!("{base}/{name}")).await.unwrap();

    // Dropped even when the test fails.
    let filled = pool.clone();
    let run = async move {
        fill(&filled, before).await;
        test(filled).await;
    };
    let result = tokio::spawn(run).await;
    pool.close().await;
    admin.execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str()).await.unwrap();
    if let Err(failure) = result {
        std::panic::resume_unwind(failure.into_panic());
    }
}

async fn fill(pool: &PgPool, before: &'static str) {
    // What only psql or a later server reads, and the owners.
    let only_psql =
        |line: &&str| !line.starts_with('\\') && !line.contains("transaction_timeout") && !line.contains(" OWNER TO ");
    let schema: Vec<&str> =
        SCHEMA.trim_start_matches('\u{feff}').lines().filter(only_psql).collect();
    let mut db = pool.acquire().await.unwrap();
    db.execute(schema.join("\n").as_str()).await.unwrap();
    db.execute("RESET ALL").await.unwrap();
    for script in [SEED_TABLES].into_iter().chain(MIGRATIONS).chain([before, PILES, OBJECTS, REPAIRS, FRESHNESS, FIELDS, FARM_WORK, WILDLIFE, DEEDS, COMBAT, DUELS, GROUPS, PARCELS, SURVEYS, RANKS]) {
        db.execute(script).await.unwrap();
    }
}
