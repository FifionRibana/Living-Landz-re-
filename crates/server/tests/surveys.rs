//! The teams that mark out a parcel, from the order to the report, on a real database: see `common`.

mod common;

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use bevy::math::Vec2;
use common::on_new_database;
use server::action_processor::ActionProcessor;
use server::database::client::DatabaseTables;
use server::database::tables::outsiders;
use server::dev::DevConfig;
use server::networking::server::bridge::{BridgeEvent, NetworkBridge, create_bridge};
use server::world::resources::YmirMap;
use server::world::systems::{build_ymir_globals, setup_grid_config};
use server::world::territory::parcels::{Parcels, claim_home, give_old_domains_a_home};
use shared::GameState;
use shared::grid::GridCell;
use shared::protocol::survey::{ExpansionMsg, Report, SurveyMsg};
use shared::territory::rations;
use sqlx::{Executor, PgPool};

/// Ana leads the domain 1, Bo the domain 2. Cleo is a surveyor, Dan and Eli help.
const PLAYER: u64 = 5;
const OTHER: u64 = 6;
const LORD: u64 = 1;
const CLEO: u64 = 3;
const DAN: u64 = 4;
const ELI: u64 = 5;
/// The seed of a parcel with this secret, on the map of the fixture.
const HOME: GridCell = GridCell { q: 19, r: 10 };
const LAND: &str = "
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

async fn people(pool: &PgPool) -> (ActionProcessor, NetworkBridge) {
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

/// The last expansion told to a player, and why things were refused to them.
fn heard(bridge: &NetworkBridge, player: u64) -> (ExpansionMsg, Vec<String>) {
    let (mut told, mut words) = (ExpansionMsg::default(), Vec::new());
    // A drain stops after some events.
    for event in std::iter::repeat_with(|| bridge.drain()).take_while(|some| !some.is_empty()).flatten() {
        match event {
            BridgeEvent::SendExpansion { player_id, expansion } if player_id == player => told = expansion,
            BridgeEvent::SendActionError { player_id, reason } if player_id == player => words.push(reason),
            _ => {}
        }
    }
    (told, words)
}

async fn run(pool: &PgPool, sql: &str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

async fn number(pool: &PgPool, sql: &str) -> f64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// Ana's domain has all it needs, and shows where a team can go.
async fn ready(pool: &PgPool, people: &ActionProcessor, bridge: &NetworkBridge) -> Vec<GridCell> {
    claim_home(pool, 1, HOME).await.unwrap();
    run(pool, "UPDATE organizations.organizations SET population = 60 WHERE id = 1").await;
    people.show_expansion(PLAYER).await;
    heard(bridge, PLAYER).0.sides
}

async fn land(pool: &PgPool, domain: i64) -> HashSet<GridCell> {
    let cells: Vec<(i32, i32)> =
        sqlx::query_as("SELECT cell_q, cell_r FROM organizations.territory_cells WHERE organization_id = $1")
            .bind(domain)
            .fetch_all(pool)
            .await
            .unwrap();
    cells.into_iter().map(|(q, r)| GridCell { q, r }).collect()
}

const LATER: &str = "UPDATE organizations.surveys SET next_at = next_at - interval '60 days' WHERE outcome IS NULL";
const LEVEL: &str = "SELECT (100 * hours)::float8 FROM units.unit_skills WHERE unit_id = 3
    AND skill_id = (SELECT id FROM units.skills WHERE slug = 'surveying')";
const FOOD: &str = "SELECT (coalesce((SELECT sum(quantity) FROM resources.item_instances WHERE item_id = 4), 0)
    + coalesce((SELECT sum(parts) FROM organizations.started_goods), 0))::float8";

#[tokio::test]
async fn a_team_leaves_sets_its_posts_and_brings_back_a_parcel() {
    on_new_database("survey", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        let (people, bridge) = people(&pool).await;
        let leave = |side, helpers: &[u64]| SurveyMsg::Leave { side, surveyor: CLEO, helpers: helpers.to_vec() };
        claim_home(&pool, 1, HOME).await.unwrap();
        people.show_expansion(PLAYER).await;
        let side = heard(&bridge, PLAYER).0.sides[0];
        people.survey(PLAYER, leave(side, &[DAN, ELI])).await;
        assert_eq!(heard(&bridge, PLAYER).1, ["L'équipe ne part pas. Il manque encore 1 habitant"]);
        run(&pool, "UPDATE organizations.organizations SET population = 60 WHERE id = 1").await;
        for (helpers, why) in [(vec![LORD], "gens du domaine"), (vec![2], "gens du domaine"), ((10..19).collect(), "8 aides")] {
            people.survey(PLAYER, leave(side, &helpers)).await;
            let words = heard(&bridge, PLAYER).1;
            assert!(words[0].contains(why), "{words:?}");
        }
        run(&pool, "UPDATE resources.item_instances SET quantity = 3").await;
        people.survey(PLAYER, leave(side, &[DAN, ELI])).await;
        assert!(heard(&bridge, PLAYER).1[0].contains("il n'y en a que 3"));
        run(&pool, "UPDATE resources.item_instances SET quantity = 100").await;

        // Away for real: no work, no journey, and the beasts can find them.
        people.survey(PLAYER, leave(side, &[DAN, ELI])).await;
        let (told, words) = heard(&bridge, PLAYER);
        assert_eq!(words, [""; 0]);
        let team = told.team.unwrap();
        assert!(told.sides.is_empty() && team.posts.is_empty());
        assert_eq!((team.people.len(), team.cell), (3, side));
        let packed = team.food;
        assert!((rations(30.0, 2)..=rations(5.0, 2)).contains(&packed), "{packed}");
        assert_eq!(number(&pool, FOOD).await, 100.0 - packed);
        people.survey(PLAYER, SurveyMsg::Leave { side, surveyor: DAN, helpers: vec![] }).await;
        assert!(heard(&bridge, PLAYER).1[0].contains("déjà"));
        run(&pool, "DELETE FROM buildings.buildings_base WHERE id > 16").await;
        let met: Vec<u64> = outsiders(&pool).await.unwrap().into_iter().map(|one| one.id).collect();
        assert!(met.contains(&CLEO), "{met:?}");

        // Nothing before its time. Then one post, and only this one.
        people.advance_surveys().await;
        assert!(bridge.drain().is_empty());
        run(&pool, "UPDATE organizations.surveys SET next_at = now()").await;
        people.advance_surveys().await;
        let team = heard(&bridge, PLAYER).0.team.unwrap();
        assert_eq!(team.posts, [team.cell]);
        assert_ne!(team.cell, side);
        let first = team.cell;

        // A beast keeps them until the morning.
        let morning = number(&pool, "SELECT extract(epoch FROM now() + interval '30 days')::float8").await as u64;
        let held = "SELECT extract(epoch FROM next_at)::float8 FROM organizations.surveys";
        assert!(people.delay_survey(&[DAN], morning).await);
        assert!(!people.delay_survey(&[LORD], morning + 9).await);
        assert_eq!(number(&pool, held).await, morning as f64);

        // The server stops for two months: another one goes on from the same post, and catches up.
        drop(people);
        let (people, bridge) = self::people(&pool).await;
        let practised = number(&pool, LEVEL).await;
        run(&pool, LATER).await;
        people.advance_surveys().await;
        let (told, _) = heard(&bridge, PLAYER);
        assert_eq!(told.team, None);
        let Some(Report::Done { posts, cells, trees, .. }) = told.report.clone() else { panic!("{told:?}") };
        assert_eq!(posts[0], first);
        assert!(trees.is_some());
        assert!(number(&pool, LEVEL).await > practised);

        // The whole parcel is theirs, one step away from the first, and everyone is home.
        let parcels = Parcels::read(&pool).await.unwrap();
        let won = parcels.cells_of(parcels.parcel_of(first));
        assert!(cells as usize <= won.len());
        let ours = land(&pool, 1).await;
        assert_eq!(won.iter().filter(|cell| ours.contains(cell)).count(), cells as usize);
        assert!(posts.iter().all(|post| won.contains(post)));
        let steps: Vec<(bool, i16)> = sqlx::query_as("SELECT home, steps FROM organizations.parcels ORDER BY steps").fetch_all(&pool).await.unwrap();
        assert_eq!(steps, [(true, 0), (false, 1)]);
        let home = "SELECT count(*)::float8 FROM units.units WHERE id IN (3, 4, 5) AND current_cell_q = 19 AND current_cell_r = 10
                    AND slot_index IS NOT DISTINCT FROM CASE id WHEN 3 THEN 1 WHEN 4 THEN 2 END";
        assert_eq!(number(&pool, home).await, 3.0);
        assert_eq!(number(&pool, FOOD).await, 100.0);

        // The next one asks for more, and the days start again. The report stays until it is read.
        let (has, needed) = told.stage.unwrap();
        assert_eq!((has.days, has.dwellings, needed.people), (0.0, 7.0, 160.0));
        people.survey(PLAYER, SurveyMsg::Look).await;
        assert!(heard(&bridge, PLAYER).0.report.is_some());
        people.survey(PLAYER, SurveyMsg::Read).await;
        assert_eq!(heard(&bridge, PLAYER).0.report, None);
    })
    .await;
}

#[tokio::test]
async fn the_first_to_close_the_loop_wins() {
    on_new_database("survey_race", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        let (people, bridge) = people(&pool).await;
        let side = ready(&pool, &people, &bridge).await[0];
        let leave = SurveyMsg::Leave { side, surveyor: CLEO, helpers: vec![DAN] };
        people.survey(PLAYER, leave.clone()).await;
        let packed = heard(&bridge, PLAYER).0.team.unwrap().food;
        run(&pool, "UPDATE organizations.surveys SET next_at = now()").await;
        people.advance_surveys().await;
        let at = heard(&bridge, PLAYER).0.team.unwrap().cell;
        // Meanwhile, Bo gets it.
        claim_home(&pool, 2, at).await.unwrap();
        run(&pool, LATER).await;
        people.advance_surveys().await;
        let mut told = None;
        let mut warned = Vec::new();
        for event in bridge.drain() {
            match event {
                BridgeEvent::SendExpansion { player_id: PLAYER, expansion } => told = Some(expansion),
                BridgeEvent::SendActionError { player_id: OTHER, reason } => warned.push(reason),
                _ => {}
            }
        }
        assert_eq!(told.unwrap().report, Some(Report::Taken { by: Some("Bois-Clair".into()), at }));
        assert_eq!(warned, ["Des arpenteurs sont venus sur votre terre : ils sont de Les Ormes"]);
        assert_eq!(number(&pool, FOOD).await, 100.0 - packed / 2.0);
        assert!(land(&pool, 1).await.is_disjoint(&land(&pool, 2).await));

        // They go back there: they see it at the first post, and no post is shown.
        people.survey(PLAYER, SurveyMsg::Read).await;
        people.survey(PLAYER, leave).await;
        assert_eq!(heard(&bridge, PLAYER).1, [""; 0]);
        run(&pool, LATER).await;
        people.advance_surveys().await;
        assert!(matches!(heard(&bridge, PLAYER).0.report, Some(Report::Taken { .. })));
        assert_eq!(number(&pool, "SELECT max(posts)::float8 FROM organizations.surveys WHERE id = (SELECT max(id) FROM organizations.surveys)").await, 0.0);
    })
    .await;
}

#[tokio::test]
async fn a_team_called_back_or_lost_gets_nothing() {
    on_new_database("survey_recall", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        let (people, bridge) = people(&pool).await;
        let side = ready(&pool, &people, &bridge).await[0];
        let before = land(&pool, 1).await;
        let leave = SurveyMsg::Leave { side, surveyor: CLEO, helpers: vec![DAN] };
        people.survey(PLAYER, leave.clone()).await;
        let packed = heard(&bridge, PLAYER).0.team.unwrap().food;
        people.survey(PLAYER, SurveyMsg::Recall).await;
        let told = heard(&bridge, PLAYER).0;
        assert_eq!((told.report, told.team), (Some(Report::Recalled), None));
        assert!(told.sides.contains(&side));
        assert_eq!(number(&pool, FOOD).await, 100.0 - packed / 2.0);
        people.survey(PLAYER, SurveyMsg::Recall).await;
        assert!(heard(&bridge, PLAYER).1[0].contains("Personne n'est parti"));

        // Without Cleo, Dan goes on. Without Dan either, it is over.
        people.survey(PLAYER, leave).await;
        run(&pool, "DELETE FROM units.units WHERE id = 3").await;
        run(&pool, "UPDATE organizations.surveys SET next_at = now() WHERE outcome IS NULL").await;
        people.advance_surveys().await;
        let team = heard(&bridge, PLAYER).0.team.unwrap();
        assert_eq!((team.surveyor, team.people.as_slice()), (Some(DAN), [DAN].as_slice()));
        run(&pool, "DELETE FROM units.units WHERE id = 4").await;
        run(&pool, LATER).await;
        people.advance_surveys().await;
        assert_eq!(heard(&bridge, PLAYER).0.report, Some(Report::Lost));
        assert_eq!(land(&pool, 1).await, before);
    })
    .await;
}

#[tokio::test]
async fn an_old_domain_can_grow_too() {
    on_new_database("survey_old", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        let (people, bridge) = people(&pool).await;
        run(&pool, "INSERT INTO organizations.territory_cells (organization_id, cell_q, cell_r)
                    SELECT 1, q, r FROM generate_series(18, 32) q, generate_series(8, 22) r").await;
        give_old_domains_a_home(&pool).await.unwrap();
        run(&pool, "UPDATE organizations.organizations SET population = 60 WHERE id = 1").await;
        people.show_expansion(PLAYER).await;
        let (told, _) = heard(&bridge, PLAYER);
        // Its days count from its foundation.
        let (has, needed) = told.stage.unwrap();
        assert!(has.covers(&needed), "{has:?} {needed:?}");
        let before = land(&pool, 1).await.len();
        let side = told.sides[0];
        people.survey(PLAYER, SurveyMsg::Leave { side, surveyor: CLEO, helpers: vec![] }).await;
        let words = heard(&bridge, PLAYER).1;
        assert!(words.is_empty(), "{words:?}");
        run(&pool, LATER).await;
        people.advance_surveys().await;
        let Some(Report::Done { cells, .. }) = heard(&bridge, PLAYER).0.report else { panic!("{side:?}") };
        assert!(cells > 0);
        assert_eq!(land(&pool, 1).await.len(), before + cells as usize);
    })
    .await;
}
