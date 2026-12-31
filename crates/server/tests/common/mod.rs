//! A database of its own for a test, with the schema of the game. It never touches another one.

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

/// Runs a test on a new database, and drops it afterwards. `TEST_DATABASE_URL` says where to make
/// it, with the right to do so: `postgres://postgres:…@localhost/postgres`. Without it, nothing
/// is tested.
pub async fn on_new_database<F: Future<Output = ()> + Send + 'static>(
    name: &str,
    test: impl FnOnce(PgPool) -> F,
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

    // What only psql or a later server reads, and the owners.
    let only_psql =
        |line: &&str| !line.starts_with('\\') && !line.contains("transaction_timeout") && !line.contains(" OWNER TO ");
    let schema: Vec<&str> =
        SCHEMA.trim_start_matches('\u{feff}').lines().filter(only_psql).collect();
    let mut db = pool.acquire().await.unwrap();
    db.execute(schema.join("\n").as_str()).await.unwrap();
    db.execute("RESET ALL").await.unwrap();
    for script in [SEED_TABLES].into_iter().chain(MIGRATIONS) {
        db.execute(script).await.unwrap();
    }
    drop(db);

    // Dropped even when the test fails.
    let result = tokio::spawn(test(pool.clone())).await;
    pool.close().await;
    admin.execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str()).await.unwrap();
    if let Err(failure) = result {
        std::panic::resume_unwind(failure.into_panic());
    }
}
