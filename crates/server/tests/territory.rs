//! Where a lord may build, and what a street taken away leaves, on a real database: see `common`.

mod common;

use std::path::Path;
use std::sync::Arc;

use bevy::math::Vec2;
use common::on_new_database;
use server::action_processor::ActionProcessor;
use server::database::client::DatabaseTables;
use server::database::tables::BuildingsTable;
use server::dev::DevConfig;
use server::networking::server::bridge::{BridgeEvent, NetworkBridge, create_bridge};
use server::road::RoadSegment;
use server::world::resources::YmirMap;
use server::world::territory::parcels::{Parcels, claim_home, give_old_domains_a_home, holder_near};
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::grid::GridCell;
use shared::protocol::messages::{DomainMsg, EraseStreetMsg};
use shared::{BuildingBaseData, BuildingData, BuildingTypeEnum, GameState, RoadType};
use sqlx::PgPool;

const PLAYER: u64 = 5;
const LORD: u64 = 1;

/// A meadow with a pond in (6, 6). Ana holds q 0 to 7, Bo q 8 and 9, nobody the rest.
const LAND: &str = "
    ALTER TABLE buildings.buildings_base DROP CONSTRAINT IF EXISTS buildings_base_category_id_fkey,
        DROP CONSTRAINT IF EXISTS buildings_base_building_type_id_fkey;
    INSERT INTO game.languages (id, name, code) VALUES (1, 'French', 'fr') ON CONFLICT DO NOTHING;
    INSERT INTO units.professions (id, slug, name) VALUES (0, 'unknown', 'Unknown') ON CONFLICT DO NOTHING;
    INSERT INTO terrain.biome_types (id, name) VALUES (5, 'Grassland'), (13, 'Lake') ON CONFLICT DO NOTHING;
    INSERT INTO terrain.road_categories (id, name) VALUES (1, 'DirtPath') ON CONFLICT DO NOTHING;
    INSERT INTO terrain.road_types (id, category_id, variant) VALUES (1, 1, 'basic') ON CONFLICT DO NOTHING;
    INSERT INTO game.players (id, family_name, language_id, origin_location) VALUES (5, 'Ormes', 1, ''), (6, 'B', 1, '');
    INSERT INTO units.units (id, player_id, is_lord, first_name, last_name, current_cell_q, current_cell_r,
        current_chunk_x, current_chunk_y, profession_id, born_at)
    VALUES (1, 5, true, 'Ana', 'Ormes', 0, 0, 0, 0, 0, now()), (2, 6, true, 'Bo', 'B', 9, 0, 0, 0, 0, now());
    INSERT INTO organizations.organization_types (id, name, category, requires_territory)
    VALUES (1, 'Hamlet', 'Territorial', false) ON CONFLICT DO NOTHING;
    INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id)
    VALUES (1, 'Les Ormes', 1, 1), (2, 'Bois-Clair', 1, 2);
    INSERT INTO organizations.territory_cells (organization_id, cell_q, cell_r)
    SELECT CASE WHEN q < 8 THEN 1 ELSE 2 END, q, r FROM generate_series(0, 9) q, generate_series(0, 9) r;";

fn cell(q: i32, r: i32) -> GridCell {
    GridCell { q, r }
}

async fn people(pool: &PgPool) -> (ActionProcessor, NetworkBridge) {
    let grid = setup_grid_config();
    for (q, r) in (-4..=12).flat_map(|q| (-4..=12).map(move |r| (q, r))) {
        let chunk = cell(q, r).to_chunk_id(&grid.layout);
        sqlx::query("INSERT INTO terrain.cells (q, r, biome_id, chunk_x, chunk_y) VALUES ($1, $2, $3, $4, $5)")
            .bind(q)
            .bind(r)
            .bind(if (q, r) == (6, 6) { 13_i16 } else { 5 })
            .bind(chunk.x)
            .bind(chunk.y)
            .execute(pool)
            .await
            .unwrap();
    }
    let (bridge, sender, _) = create_bridge();
    let mut game = GameState::new(pool.clone());
    game.initialize_caches().await.unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extract_64.ymir");
    let (world, _) = build_ymir_globals("extract", &YmirMap::load_dir(&dir).unwrap(), setup_grid_config(), Vec2::ONE);
    let people = ActionProcessor::new(
        Arc::new(DatabaseTables::new(pool.clone())),
        Arc::new(game),
        Arc::new(grid),
        Arc::new(DevConfig::from_env()),
        Arc::new(sender),
        "extract".into(),
        Arc::new(world),
    );
    (people, bridge)
}

async fn street(pool: &PgPool, path: &[GridCell]) {
    let segment = RoadSegment {
        id: 0,
        start_cell: path[0],
        end_cell: path[path.len() - 1],
        cell_path: path.to_vec(),
        points: vec![Vec2::ZERO, Vec2::ONE],
        importance: 1,
        road_type: RoadType::default(),
    };
    DatabaseTables::new(pool.clone()).road_segments.save_road_segment(&segment).await.unwrap();
}

fn building(id: u64, at: GridCell, kind: BuildingTypeEnum) -> BuildingData {
    BuildingData {
        base_data: BuildingBaseData {
            id,
            category: kind.category(),
            building_type_id: kind.to_id(),
            chunk: at.to_chunk_id(&setup_grid_config().layout),
            cell: at,
            place: None,
            tiers: [None; 3],
            worked: false,
            created_at: 0,
            quality: 50.0,
            condition: 100.0,
            lost: 0,
        },
    }
}

/// What the last events say of Ana's domain, and why something was refused to her.
fn heard(bridge: &NetworkBridge) -> (Option<DomainMsg>, Option<String>) {
    let (mut domain, mut refusal) = (None, None);
    for event in bridge.drain() {
        match event {
            BridgeEvent::SendDomain { player_id: PLAYER, domain: said } => domain = Some(said),
            BridgeEvent::SendActionError { player_id: PLAYER, reason } => refusal = Some(reason),
            _ => {}
        }
    }
    (domain, refusal)
}

#[tokio::test]
async fn a_lord_builds_in_their_domain_and_along_their_streets() {
    use BuildingTypeEnum::*;
    on_new_database("siting", LAND, |pool| async move {
        let (people, bridge) = people(&pool).await;
        let way: Vec<_> = (1..=5).map(|q| cell(q, 3)).collect();
        street(&pool, &way).await;
        let mut db = pool.acquire().await.unwrap();
        let mut answers = Vec::new();
        for (at, kind) in [
            (cell(3, 4), Forge),
            (cell(3, 6), Forge),
            (cell(3, 4), HuttePalierI),
            (cell(3, 5), HuttePalierI),
            (cell(8, 3), Forge),
            (cell(3, -2), Forge),
            (cell(6, 6), Forge),
            (cell(3, 3), Forge),
            (cell(40, 40), Forge),
        ] {
            answers.push(people.check_building(&mut db, LORD, at, kind).await.err().unwrap_or_default());
        }
        let expected = [
            "", "Aucune rue à côté", "", "Aucune rue à côté", "Cette terre est à Bois-Clair",
            "Hors du domaine", "On ne bâtit pas sur l’eau", "", "Terre encore inconnue",
        ];
        assert_eq!(answers, expected);
        // Dwellings lead to others.
        BuildingsTable::insert(&mut db, &building(10, cell(3, 4), HuttePalierI), true).await.unwrap();
        people.check_building(&mut db, LORD, cell(3, 5), HuttePalierI).await.unwrap();
        assert!(people.check_building(&mut db, LORD, cell(3, 5), Forge).await.is_err());

        // A street goes on from another, out of the domain too, but never over the land of others.
        people.check_street(LORD, &[cell(3, 3), cell(3, 2), cell(3, 1), cell(3, 0), cell(3, -1)]).await.unwrap();
        let taken = people.check_street(LORD, &[cell(5, 3), cell(6, 3), cell(7, 3), cell(8, 3)]).await;
        assert_eq!(taken.unwrap_err(), "Cette terre est à Bois-Clair");
        assert!(people.check_street(LORD, &[cell(1, 8), cell(2, 8)]).await.is_err());

        // Without the end of the street, the forge works at three quarters and its lord is told.
        let forge = building(11, cell(5, 4), Forge);
        BuildingsTable::insert(&mut db, &forge, true).await.unwrap();
        assert_eq!(people.ease_of_way(Some(&forge)).await.unwrap(), 1.0);
        people.erase_street(PLAYER, EraseStreetMsg { from: cell(3, 3), to: cell(5, 3) }).await;
        let (domain, refusal) = heard(&bridge);
        assert_eq!(refusal, None);
        let domain = domain.unwrap();
        assert_eq!(domain.isolated, [(cell(5, 4), Forge.to_id())]);
        assert_eq!((domain.cells.len(), domain.others.len(), domain.others[0].cells.len()), (80, 1, 20));
        assert_eq!(people.ease_of_way(Some(&forge)).await.unwrap(), 0.75);
        // What was there never needs a street to grow: this one only has no place on its cell.
        let grows = people.check_building(&mut db, LORD, cell(5, 4), Forge).await.unwrap_err();
        assert!(grows.contains("s'agrandir"), "{grows}");
        // The rest of the street still serves.
        people.check_building(&mut db, LORD, cell(2, 4), Forge).await.unwrap();
        people.erase_street(PLAYER, EraseStreetMsg { from: cell(3, 3), to: cell(5, 3) }).await;
        assert!(heard(&bridge).1.is_some_and(|why| why.contains("Aucune rue")));

        // The market: 4 % of the time for each cell.
        assert_eq!(people.lost_to_market(cell(5, 4)).await.unwrap(), 0.0);
        BuildingsTable::insert(&mut db, &building(12, cell(0, 4), PlaceMarche), true).await.unwrap();
        assert!((people.lost_to_market(cell(5, 4)).await.unwrap() - 0.2).abs() < 1e-9);
    })
    .await;
}

#[tokio::test]
async fn nobody_erases_the_street_of_another() {
    on_new_database("streets", LAND, |pool| async move {
        let (people, bridge) = people(&pool).await;
        let way: Vec<_> = (6..=9).map(|q| cell(q, 3)).collect();
        street(&pool, &way).await;
        let outside: Vec<_> = (0..=3).map(|q| cell(q, -3)).collect();
        street(&pool, &outside).await;
        for (from, to, why) in [(way[0], way[3], "Bois-Clair"), (outside[0], outside[3], "Hors du domaine")] {
            people.erase_street(PLAYER, EraseStreetMsg { from, to }).await;
            let said = heard(&bridge).1.unwrap();
            assert!(said.contains(why), "{said}");
        }
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM terrain.road_segments").fetch_one(&pool).await.unwrap();
        assert_eq!(left, 2);
    })
    .await;
}

/// Ana founds: a domain with one person at its head.
async fn domain(pool: &PgPool, id: i64, at: GridCell) {
    sqlx::query(
        "INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id,
             headquarters_cell_q, headquarters_cell_r) VALUES ($1, 'D' || $1, 1, 1, $2, $3)",
    )
    .bind(id)
    .bind(at.q)
    .bind(at.r)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_parcel_has_only_one_master() {
    on_new_database("parcels", LAND, |pool| async move {
        let parcels = Parcels::read(&pool).await.unwrap();
        // Far from Ana and Bo, two cells of the same parcel and one of the next.
        let first = cell(200, 200);
        let whole = parcels.cells_of(parcels.parcel_of(first));
        let beside = whole.iter().flat_map(|cell| cell.neighbors()).find(|next| !whole.contains(next)).unwrap();
        assert_eq!(holder_near(&pool, first).await.unwrap(), None);
        for (id, at) in [(3, first), (4, whole[0]), (5, beside)] {
            domain(&pool, id, at).await;
        }
        let mut got = claim_home(&pool, 3, first).await.unwrap();
        got.sort_by_key(|cell| (cell.q, cell.r));
        let mut expected = whole.clone();
        expected.sort_by_key(|cell| (cell.q, cell.r));
        assert_eq!(got, expected);
        assert_eq!(holder_near(&pool, whole[0]).await.unwrap().as_deref(), Some("D3"));
        claim_home(&pool, 4, whole[0]).await.unwrap_err();
        let held = "SELECT count(*) FROM organizations.territory_cells WHERE organization_id = 4";
        assert_eq!(sqlx::query_scalar::<_, i64>(held).fetch_one(&pool).await.unwrap(), 0);
        claim_home(&pool, 5, beside).await.unwrap();

        // Ended, a domain leaves its parcel to others.
        sqlx::query("DELETE FROM organizations.organizations WHERE id = 3").execute(&pool).await.unwrap();
        claim_home(&pool, 4, whole[0]).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn an_old_domain_keeps_its_cells() {
    on_new_database("old_domains", LAND, |pool| async move {
        let count = "SELECT organization_id, count(*) FROM organizations.territory_cells GROUP BY 1 ORDER BY 1";
        let before: Vec<(i64, i64)> = sqlx::query_as(count).fetch_all(&pool).await.unwrap();
        // Twice: the second time changes nothing.
        for _ in 0..2 {
            give_old_domains_a_home(&pool).await.unwrap();
        }
        let after: Vec<(i64, i64)> = sqlx::query_as(count).fetch_all(&pool).await.unwrap();
        assert_eq!(before, after);
        let homes: Vec<(i64, i16, bool)> =
            sqlx::query_as("SELECT organization_id, steps, home FROM organizations.parcels ORDER BY 1")
                .fetch_all(&pool)
                .await
                .unwrap();
        // Bo's twenty cells may all lie in the parcel of Ana.
        assert_eq!(homes[0], (1, 0, true));
        assert!(homes.len() <= 2);
        // Nobody starts in what they only hold in part.
        assert!(holder_near(&pool, cell(9, 9)).await.unwrap().is_some());
    })
    .await;
}
