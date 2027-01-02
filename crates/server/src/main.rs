use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use lightyear::prelude::server::*;
use lightyear::prelude::*;

use std::fs;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

mod action_processor;
mod auth;
mod database;
mod dev;
mod exploration;
mod farming;
mod tending;
mod fights;
mod game_data;
mod guarding;
mod http;
mod networking;
mod keeping;
mod outlook;
mod population;
mod road;
mod siting;
mod standing;
mod surveys;
mod units;
mod upkeep;
mod utils;
mod wildlife;
mod work;
mod world;

// Convenience aliases for the new lightyear module
use networking::server::bridge;
use networking::server::systems::NetworkGamePlugin;

/// Gives Bevy systems access to the tokio runtime and shared server state.
/// Kept for future use — any Bevy system that needs async DB access can use this.
#[derive(Resource)]
pub struct AsyncBridge {
    pub runtime: tokio::runtime::Handle,
    pub db_tables: Arc<database::client::DatabaseTables>,
    pub game_state: Arc<shared::GameState>,
    pub grid_config: Arc<shared::grid::GridConfig>,
}

fn main() {
// Set up dual logging: console + file (truncated on each launch)
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open("server.log")
        .expect("Failed to open server.log");

    tracing_subscriber::registry()
        .with(EnvFilter::new(
            "info,wgpu=error,naga=warn,lightyear=warn,sqlx=warn,hyper=warn",
        ))
        .with(fmt::layer().with_writer(std::io::stdout))
        .with(
            fmt::layer()
                .with_writer(std::sync::Mutex::new(file))
                .with_ansi(false),
        )
        .init();

    dotenv::dotenv().ok();

    // Build tokio runtime manually — Bevy owns the main thread,
    // tokio runs tungstenite + DB + action processing in background tasks.
    let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");

    // === All async initialization inside the runtime ===
    let init = rt.block_on(async {
        // ── Dev config ──
        let dev_config = dev::DevConfig::from_env();
        if dev_config.dev_mode {
            tracing::warn!(
                "⚡ DEV MODE ACTIVE — speed: {}x, bypass resources: {}",
                dev_config.speed_factor(),
                dev_config.bypass_resources
            );
        }
        let dev_config_arc = Arc::new(dev_config);

        // ── CLI args ──
        let args: Vec<String> = std::env::args().collect();

        // ── Map check (before the seed and the database: it needs neither) ──
        if args.iter().any(|arg| arg == "--check-map") {
            let Some(name) = args.iter().find_map(|arg| arg.strip_prefix("--map=")) else {
                tracing::error!("--check-map attend le nom de la carte : --map=<nom>");
                std::process::exit(1);
            };
            let dir = world::resources::YmirMap::dir_for(name);
            let out = dir.with_extension("check");
            match world::check_map::check_map(&dir, &out) {
                Ok(report) => {
                    report.warnings.iter().for_each(|w| tracing::warn!("{w}"));
                    report.errors.iter().for_each(|e| tracing::error!("{e}"));
                    tracing::info!(
                        "Contrôle de {name} : {} erreur(s), rapport et images dans {}",
                        report.errors.len(),
                        out.display()
                    );
                    std::process::exit(!report.errors.is_empty() as i32);
                }
                Err(e) => {
                    tracing::error!("Contrôle de {name} impossible : {e}");
                    std::process::exit(1);
                }
            }
        }

        // ── Game seed ──
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let seed_dir = manifest_dir.join("../../tools/game_seed");

        if !seed_dir.exists() {
            tracing::warn!(
                "Seed directory not found at {}, skipping game-seed",
                seed_dir.display()
            );
        } else {
            let status = std::process::Command::new("uv")
                .args(["run", "game-seed"])
                .current_dir(&seed_dir)
                .status()
                .expect("Failed to run game-seed");

            if !status.success() {
                tracing::error!("Game seed failed with status {}", status);
                std::process::exit(1);
            }
        }

        // ── Database ──
        let (db_tables, game_state) = database::client::initialize_database().await;

        let grid_config = world::systems::setup_grid_config();
        utils::chunks::fix_chunk_assignments(&db_tables.pool, &grid_config.layout).await;
        utils::portraits::fix_avatar_urls(&db_tables.pool).await;

        // ── Map selection ──
        let mut map_name = "test_island".to_string();
        if let Some(arg) = args.iter().find(|arg| arg.starts_with("--map=")) {
            map_name = arg.trim_start_matches("--map=").to_string();
        }
        tracing::info!("Using map: {}", map_name);

        // ── World source selection (--world-source flag > WORLD_SOURCE env > azgaar) ──
        let world_source_flag = args
            .iter()
            .find(|arg| arg.starts_with("--world-source="))
            .map(|arg| arg.trim_start_matches("--world-source=").to_string());
        let source_kind =
            world::resources::WorldSourceKind::resolve(world_source_flag.as_deref());
        tracing::info!("World source: {}", source_kind.as_str());

        // ── CLI commands (exit after) ──
        if args.contains(&"--clear".to_string()) {
            tracing::info!("=== Starting World Cleaning ===");
            world::systems::clear_world(&map_name, &db_tables).await;
            tracing::info!("=== Cleaning Complete - Exiting ===");
            std::process::exit(0);
        } else if args.contains(&"--save-png".to_string()) {
            tracing::info!("=== Starting Map png saving ===");
            world::systems::save_world_to_png(&map_name).await;
            tracing::info!("=== Saving Complete - Exiting ===");
            std::process::exit(0);
        } else if args.contains(&"--generate-world".to_string()) {
            tracing::info!("=== Starting World Generation ===");
            world::systems::generate_world(&map_name, &db_tables, &game_state, source_kind).await;
            tracing::info!("=== Generation Complete - Exiting ===");
            std::process::exit(0);
        } else if args.contains(&"--generate-globals".to_string()) {
            tracing::info!("=== Loading World Globals ===");
            world::systems::generate_world_globals(&map_name, &db_tables, source_kind).await;
            std::process::exit(0);
        } else if args.contains(&"--plant".to_string()) {
            tracing::info!("=== Planting the known cells ===");
            let global =
                world::systems::load_or_generate_world_globals(&map_name, &db_tables, source_kind).await;
            world::systems::replant(&global, &db_tables, &game_state).await;
            std::process::exit(0);
        } else if args.contains(&"--regen-territory".to_string()) {
            tracing::info!("=== Starting Territory Contours Regeneration ===");
            world::systems::regenerate_territory_contours(&db_tables).await;
            tracing::info!("=== Regeneration Complete - Exiting ===");
            std::process::exit(0);
        }

        // ── World globals ──
        tracing::info!("=== Loading World Globals ===");
        let world_global_state =
            world::systems::load_or_generate_world_globals(&map_name, &db_tables, source_kind).await;
        tracing::info!("✓ World globals loaded");

        // ── Territory contours (regenerate if missing after --clear) ──
        world::systems::ensure_territory_contours(&db_tables).await;

        world::territory::parcels::give_old_domains_a_home(&db_tables.pool)
            .await
            .expect("Run migrations/20270106_parcels.sql first");

        world::placement::place_old_buildings(&db_tables, &world_global_state, &grid_config).await;

        let world_global_state_arc = Arc::new(world_global_state);

        // ── Shared state ──
        let db_tables_arc = Arc::new(db_tables);
        let game_state_arc = Arc::new(game_state);
        let grid_config_arc = Arc::new(grid_config);

        let name_generator = match units::NameGenerator::load_from_files() {
            Ok(generator) => Arc::new(generator),
            Err(e) => {
                tracing::error!("Failed to load name generator: {}", e);
                std::process::exit(1);
            }
        };

        // ── Lightyear bridge: tokio ↔ Bevy ECS ──
        let (lightyear_bridge_res, bridge_sender, action_request_receiver) =
            bridge::create_bridge();
        let bridge_sender_arc = Arc::new(bridge_sender);

        // ── Action processor (receives bridge_sender to push position updates) ──
        let action_processor = Arc::new(action_processor::ActionProcessor::new(
            db_tables_arc.clone(),
            game_state_arc.clone(),
            grid_config_arc.clone(),
            dev_config_arc.clone(),
            bridge_sender_arc.clone(),
            map_name.clone(),
            world_global_state_arc.clone(),
        ));

        if let Err(e) = action_processor.load_active_actions().await {
            tracing::error!("Failed to load active actions: {}", e);
        }

        // ── HTTP auth server (shares tokio runtime) ──
        let game_server_addr: std::net::SocketAddr = format!(
            "127.0.0.1:{}",
            std::env::var("LIGHTYEAR_PORT").unwrap_or_else(|_| "5000".to_string())
        )
        .parse()
        .unwrap();
        tokio::spawn(http::start_http_server(
            db_tables_arc.clone(),
            game_server_addr,
            world_global_state_arc.clone(),
            game_state_arc.clone(),
            grid_config_arc.clone(),
        ));

        // ── Background processors ──
        action_processor::start_action_processor(action_processor.clone());
        surveys::start_surveys(action_processor.clone());

        let fights = Arc::new(fights::Fights::new(action_processor.clone(), fights::Clocks::default()));
        match fights.resume().await {
            Ok(0) => {}
            Ok(count) => tracing::info!("⚔ {count} fight(s) go on"),
            Err(e) => tracing::error!("The fights cut short do not go on: {e}"),
        }

        let wildlife = wildlife::Keeper::new(
            db_tables_arc.pool.clone(),
            world_global_state_arc.clone(),
            game_state_arc.clone(),
            dev_config_arc.clone(),
            bridge_sender_arc.clone(),
            action_processor.wilds.clone(),
        )
        .await
        .inspect_err(|e| tracing::error!("No wild animals: {e}"))
        .ok()
        .map(Arc::new);
        if let Some(keeper) = &wildlife {
            wildlife::start_wildlife(keeper.clone(), fights.clone());
        }

        // Start action RPC handler (Bevy→tokio bridge for lightyear action messages)
        networking::server::action_handler::start_action_rpc_handler(
            action_request_receiver,
            bridge_sender_arc.clone(),
            db_tables_arc.clone(),
            action_processor.clone(),
            dev_config_arc.clone(),
            game_state_arc.clone(),
            grid_config_arc.clone(),
            world_global_state_arc.clone(),
            wildlife,
            fights,
        );

        let population_system = Arc::new(population::PopulationSystem::new(
            db_tables_arc.clone(),
            bridge_sender_arc.clone(),
            name_generator.clone(),
            game_state_arc.clone(),
            dev_config_arc.clone(),
            action_processor.clone(),
        ));
        population::start_population_tick(population_system);

        // ── Return everything Bevy needs ──
        (
            db_tables_arc,
            game_state_arc,
            grid_config_arc,
            lightyear_bridge_res,
        )
    });

    let (db_tables_arc, game_state_arc, grid_config_arc, lightyear_bridge_res) = init;

    // Keep tokio runtime alive — background tasks (action processor,
    // population ticks) must survive beyond this point.
    let rt_handle = rt.handle().clone();
    std::mem::forget(rt);

    // === Build Bevy App with Lightyear ===
    App::new()
        .add_plugins(MinimalPlugins)
        .add_plugins(ServerPlugins {
            tick_duration: Duration::from_millis(50),
        })
        .add_plugins(shared::protocol::plugin::ProtocolPlugin)
        .add_plugins(NetworkGamePlugin)
        .insert_resource(lightyear_bridge_res)
        .insert_resource(AsyncBridge {
            runtime: rt_handle,
            db_tables: db_tables_arc,
            game_state: game_state_arc,
            grid_config: grid_config_arc,
        })
        .add_systems(Startup, setup_lightyear_server)
        .run();
}

/// Spawn the lightyear server entity with UDP transport.
fn setup_lightyear_server(mut commands: Commands) {
    let port: u16 = std::env::var("LIGHTYEAR_PORT")
        .unwrap_or_else(|_| "5000".to_string())
        .parse()
        .unwrap_or(5000);

    let server_addr: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();

    let netcode_cfg = server::NetcodeConfig {
        protocol_id: shared::protocol::netcode_config::PROTOCOL_ID,
        private_key: *http::auth::NETCODE_KEY,
        ..Default::default()
    };

    let server = commands
        .spawn((
            NetcodeServer::new(netcode_cfg),
            LocalAddr(server_addr),
            ServerUdpIo::default(),
        ))
        .id();
    commands.trigger(Start { entity: server });

    tracing::info!("🚀 Lightyear server started — UDP:{}", port);
}
