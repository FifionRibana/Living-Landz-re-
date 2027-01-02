//! The guard of the parcels and the ranks, on a real database: see `common`.

mod common;

use common::hamlet::*;
use common::on_new_database;
use server::action_processor::ActionProcessor;
use server::networking::server::bridge::{BridgeEvent, NetworkBridge};
use server::work::{Order, Post};
use server::world::territory::parcels::{Parcels, claim_home};
use shared::protocol::standing::Standing;
use shared::protocol::survey::{Report, SurveyMsg};
use shared::territory::Rank;
use shared::{BuildingTypeEnum, Manner, TerrainChunkId};
use sqlx::Executor;

/// What the game seed fills.
const LISTS: &str = "
    INSERT INTO actions.action_statuses (id, name) SELECT id, 'S' || id FROM generate_series(1, 6) id ON CONFLICT DO NOTHING;
    INSERT INTO organizations.organization_types (id, name, category) VALUES (2, 'Village', 'Territorial'), (5, 'Barony', 'Territorial')
    ON CONFLICT DO NOTHING;
    INSERT INTO terrain.biome_types (id, name) VALUES (5, 'Plain') ON CONFLICT DO NOTHING;";

/// The last standing told to a player, and what they were told in words.
fn heard(bridge: &NetworkBridge, player: u64) -> (Option<Standing>, Vec<String>) {
    let (mut told, mut words) = (None, Vec::new());
    for event in std::iter::repeat_with(|| bridge.drain()).take_while(|some| !some.is_empty()).flatten() {
        match event {
            BridgeEvent::SendStanding { player_id, standing } if player_id == player => told = standing.0,
            BridgeEvent::SendActionError { player_id, reason } if player_id == player => words.push(reason),
            _ => {}
        }
    }
    (told, words)
}

async fn standing(people: &ActionProcessor, bridge: &NetworkBridge, player: u64) -> Standing {
    people.show_standing(player, true).await;
    heard(bridge, player).0.unwrap()
}

#[tokio::test]
async fn a_domain_rises_and_falls_and_keeps_what_it_built() {
    on_new_database("rank", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        pool.execute(LISTS).await.unwrap();
        let (people, bridge) = people(&pool).await;
        claim_home(&pool, 1, HOME).await.unwrap();
        let kiln = BuildingTypeEnum::Briqueterie;
        let refusal = async || {
            let mut db = pool.acquire().await.unwrap();
            people.check_building(&mut db, LORD, HOME, kiln).await.unwrap_err()
        };
        run(&pool, "DELETE FROM buildings.buildings_base WHERE id = 10").await;
        run(&pool, "INSERT INTO terrain.cells (q, r, biome_id, chunk_x, chunk_y)
                    SELECT q, r, 5, 0, 0 FROM generate_series(15, 25) q, generate_series(5, 15) r ON CONFLICT DO NOTHING").await;

        // All is there but one workshop, then all of it: the days are counted from there.
        run(&pool, "UPDATE organizations.organizations SET population = 200 WHERE id = 1").await;
        run(&pool, "UPDATE buildings.buildings_base SET building_type_id = (ARRAY[1000, 1010, 240, 600])[id - 10],
                        is_built = id <> 14 WHERE id BETWEEN 11 AND 14").await;
        people.see_rank(1, LORD).await;
        let seen = standing(&people, &bridge, PLAYER).await;
        assert_eq!((seen.rank, seen.rises_at, seen.falls_at), (Rank::Hamlet, None, None));
        let missing: Vec<_> = seen.conditions.iter().filter(|one| !one.is_met()).map(|one| (one.has, one.needs)).collect();
        assert_eq!(missing, [(1, 2)]);
        run(&pool, "UPDATE buildings.buildings_base SET is_built = true").await;
        people.see_rank(1, LORD).await;
        let seen = standing(&people, &bridge, PLAYER).await;
        let since = number(&pool, "SELECT extract(epoch FROM rank_ready_since)::float8 FROM organizations.organizations WHERE id = 1").await;
        assert_eq!(seen.rises_at, Some(since + 14.0 * 86400.0));
        assert!(refusal().await.contains("village"), "{}", refusal().await);

        run(&pool, "UPDATE organizations.organizations SET rank_ready_since = now() - interval '14 days' WHERE id = 1").await;
        people.see_rank(1, LORD).await;
        assert_eq!(heard(&bridge, PLAYER).1, ["Votre domaine a grandi : hameau hier, village aujourd'hui"]);
        assert_eq!(standing(&people, &bridge, PLAYER).await.rank, Rank::Village);
        assert!(!refusal().await.contains("village"), "{}", refusal().await);

        // Under 160 people, a month later, it is a hamlet again. All that stands still stands.
        run(&pool, "UPDATE organizations.organizations SET population = 159 WHERE id = 1").await;
        people.see_rank(1, LORD).await;
        assert!(standing(&people, &bridge, PLAYER).await.falls_at.is_some());
        run(&pool, "UPDATE organizations.organizations SET rank_short_since = now() - interval '30 days' WHERE id = 1").await;
        people.see_rank(1, LORD).await;
        assert!(heard(&bridge, PLAYER).1[0].contains("redevient hameau"));
        assert_eq!(number(&pool, "SELECT count(*)::float8 FROM buildings.buildings_base").await, 6.0);

        // A barony comes from elsewhere, and is left alone.
        run(&pool, "UPDATE organizations.organizations SET organization_type_id = 5, population = 1,
                        rank_short_since = now() - interval '60 days' WHERE id = 1").await;
        people.see_rank(1, LORD).await;
        assert_eq!(number(&pool, "SELECT organization_type_id::float8 FROM organizations.organizations WHERE id = 1").await, 5.0);
    })
    .await;
}

/// The first cell of another parcel that Ana's land touches.
async fn beside(pool: &sqlx::PgPool) -> shared::grid::GridCell {
    let parcels = Parcels::read(pool).await.unwrap();
    let mut seeds: Vec<_> = parcels.sides(&land(pool, 1).await).into_keys().collect();
    seeds.sort_by_key(|seed| (seed.q, seed.r));
    seeds[0]
}

#[tokio::test]
async fn soldiers_guard_the_land_by_themselves_and_others_when_told() {
    on_new_database("guard", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        pool.execute(LISTS).await.unwrap();
        run(&pool, "INSERT INTO units.professions (id, slug, name) VALUES (3, 'warrior', 'Warrior') ON CONFLICT DO NOTHING").await;
        run(&pool, "UPDATE units.units SET profession_id = 3 WHERE id = 3").await;
        let (people, bridge) = people(&pool).await;
        claim_home(&pool, 1, HOME).await.unwrap();
        let post = Post { player_id: PLAYER, chunk_id: TerrainChunkId { x: 0, y: 0 }, cell: HOME };

        // The first parcel asks for nothing: nobody goes.
        people.keep_land(1, LORD).await;
        people.order_work(post, Order::Guard, vec![DAN], Manner::Now).await;
        assert_eq!(heard(&bridge, PLAYER).1, ["Vos terres sont gardées pour l'instant"]);

        let seed = beside(&pool).await;
        claim_home(&pool, 2, seed).await.unwrap();
        run(&pool, "UPDATE organizations.parcels SET organization_id = 1, home = false, steps = 1, condition = 50,
                        kept_until = now() - interval '7 days', seen_at = now() - interval '7 days' WHERE organization_id = 2").await;
        run(&pool, "UPDATE organizations.territory_cells SET organization_id = 1").await;
        let seen = standing(&people, &bridge, PLAYER).await;
        assert_eq!(seen.parcels.iter().map(|one| (one.home, one.condition, one.hours)).collect::<Vec<_>>(), [(true, 100, 0.0), (false, 25, 6.0)]);

        run(&pool, "UPDATE organizations.parcels SET seen_at = now() - interval '70 days', kept_until = now() - interval '70 days' WHERE home").await;
        assert_eq!(standing(&people, &bridge, PLAYER).await.parcels[0].condition, 100);

        // Cleo is a soldier. Dan would have nothing left to guard.
        people.keep_land(1, LORD).await;
        let round = "SELECT coalesce(sum(work_hours), 0)::float8 FROM actions.scheduled_actions WHERE action_type_id = 11";
        let asked = number(&pool, round).await;
        assert!((5.9..8.0).contains(&asked), "{asked}");
        people.order_work(post, Order::Guard, vec![DAN], Manner::Now).await;
        assert_eq!(heard(&bridge, PLAYER).1, ["Vos terres sont gardées pour l'instant"]);

        // Her round counts for a week, and she is free again.
        people.tick().await;
        people.finish_now(PLAYER, number(&pool, "SELECT max(id)::float8 FROM actions.scheduled_actions").await as u64).await;
        for _ in 0..3 {
            people.tick().await;
        }
        let (told, words) = heard(&bridge, PLAYER);
        assert_eq!(words, [""; 0]);
        let kept = told.unwrap().parcels[1].kept_until - number(&pool, "SELECT extract(epoch FROM now())::float8").await;
        assert!((kept / 86400.0 - 7.0).abs() < 0.1, "{kept}");
        assert_eq!(number(&pool, "SELECT count(*)::float8 FROM units.units WHERE working_on_action_id IS NOT NULL").await, 0.0);

        // Anyone may be sent, once it is time again.
        run(&pool, "UPDATE organizations.parcels SET kept_until = now() + interval '2 days' WHERE NOT home").await;
        people.order_work(post, Order::Guard, vec![DAN, ELI], Manner::Now).await;
        assert_eq!(heard(&bridge, PLAYER).1, [""; 0]);
        assert_eq!(number(&pool, "SELECT count(*)::float8 FROM units.units WHERE working_on_action_id IS NOT NULL").await, 2.0);
    })
    .await;
}

#[tokio::test]
async fn a_neighbour_takes_what_nobody_guards() {
    on_new_database("contest", "", |pool| async move {
        pool.execute(LAND).await.unwrap();
        pool.execute(LISTS).await.unwrap();
        let (people, bridge) = people(&pool).await;
        claim_home(&pool, 1, HOME).await.unwrap();
        run(&pool, "UPDATE organizations.organizations SET population = 60 WHERE id = 1").await;
        let seed = beside(&pool).await;
        claim_home(&pool, 2, seed).await.unwrap();
        let parcels = Parcels::read(&pool).await.unwrap();
        let side = parcels.sides(&land(&pool, 1).await)[&seed];
        let weak = async || people.expansion_of(PLAYER).await.unwrap().weak;
        assert_eq!(weak().await, []);
        // Never the first one, whatever its state.
        let left = "UPDATE organizations.parcels SET kept_until = now() - interval '29 days', seen_at = now() - interval '29 days'
                    WHERE organization_id = 2";
        run(&pool, left).await;
        assert_eq!(weak().await, []);
        run(&pool, "UPDATE organizations.parcels SET home = false, steps = 1 WHERE organization_id = 2").await;
        assert_eq!(weak().await, [side]);
        assert!(standing(&people, &bridge, OTHER).await.parcels[0].contestable);
        let leave = SurveyMsg::Leave { side, surveyor: CLEO, helpers: vec![DAN] };

        // Its master comes back before the end: the team sees it, and gets nothing.
        people.survey(PLAYER, leave.clone()).await;
        assert_eq!(heard(&bridge, PLAYER).1, [""; 0]);
        run(&pool, "UPDATE organizations.surveys SET next_at = now() WHERE outcome IS NULL").await;
        people.advance_surveys().await;
        let before = land(&pool, 2).await;
        run(&pool, "UPDATE organizations.parcels SET condition = 20, seen_at = now(), kept_until = now() + interval '1 day' WHERE organization_id = 2").await;
        run(&pool, LATER).await;
        people.advance_surveys().await;
        assert!(matches!(people.expansion_of(PLAYER).await.unwrap().report, Some(Report::Taken { .. })));
        assert_eq!(land(&pool, 2).await, before);
        bridge.drain();

        // Nobody comes: it changes hands at the end of the walk, whole, and at once.
        people.survey(PLAYER, SurveyMsg::Read).await;
        run(&pool, left).await;
        people.survey(PLAYER, leave).await;
        run(&pool, LATER).await;
        people.advance_surveys().await;
        let (_, words) = heard(&bridge, OTHER);
        assert_eq!(words, ["Les Ormes a borné une de vos terres que personne ne gardait : elle est à eux"]);
        assert!(matches!(people.expansion_of(PLAYER).await.unwrap().report, Some(Report::Done { .. })));
        assert!(land(&pool, 2).await.is_empty());
        assert!(before.is_subset(&land(&pool, 1).await));
        assert_eq!(number(&pool, "SELECT count(*)::float8 FROM organizations.parcels WHERE organization_id = 1 AND condition = 100").await, 2.0);
    })
    .await;
}
