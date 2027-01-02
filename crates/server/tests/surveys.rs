//! The teams that mark out a parcel, from the order to the report, on a real database: see `common`.

mod common;

use common::hamlet::*;
use common::on_new_database;
use server::action_processor::ActionProcessor;
use server::database::tables::outsiders;
use server::networking::server::bridge::{BridgeEvent, NetworkBridge};
use server::world::territory::parcels::{Parcels, claim_home, give_old_domains_a_home};
use shared::grid::GridCell;
use shared::protocol::survey::{ExpansionMsg, Report, SurveyMsg};
use shared::territory::rations;
use sqlx::{Executor, PgPool};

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

/// Ana's domain has all it needs, and shows where a team can go.
async fn ready(pool: &PgPool, people: &ActionProcessor, bridge: &NetworkBridge) -> Vec<GridCell> {
    claim_home(pool, 1, HOME).await.unwrap();
    run(pool, "UPDATE organizations.organizations SET population = 60 WHERE id = 1").await;
    people.show_expansion(PLAYER).await;
    heard(bridge, PLAYER).0.sides
}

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
