//! The fights, from an encounter to what they leave, on a real database: see `common`.

mod common;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::math::Vec2;
use common::on_new_database;
use server::action_processor::ActionProcessor;
use server::database::client::DatabaseTables;
use server::database::tables::{load_stories, outsiders, who_fights};
use server::dev::DevConfig;
use server::fights::{Clocks, Fights};
use server::networking::server::bridge::{BridgeEvent, NetworkBridge, create_bridge};
use server::wildlife::Deed;
use server::world::resources::YmirMap;
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::protocol::messages::EquipItemMsg;
use shared::{EquipmentSlotEnum, GameState};
use shared::combat::{Action, Posture, Reaction};
use shared::grid::GridCell;
use shared::protocol::combat::{Choice, FightChoiceMsg, FightMsg, SetStanceMsg, Stage, Stance};
use shared::protocol::people::LifeEvent;
use shared::wildlife::Meeting;
use sqlx::PgPool;

const PLAYER: u64 = 5;
const CELL: GridCell = GridCell { q: 14, r: 5 };
const WOLF: i16 = 1;
const BEAR: i16 = 2;

/// Ana the lord is at home; Bo and Cleo are outside, Bo with a sword and leather; Dan knows
/// medicine.
const PEOPLE: &str = r#"
    INSERT INTO wildlife.species (id, slug, params) VALUES
    (1, 'wolf', '{"diet": "meat", "temp_min_c": -20, "temp_max_c": 16, "group": [3, 8], "senses": 5,
        "temper": "pack", "active": "night", "minutes_per_cell": 6, "biomes": {"Taiga": 3}, "loot": {"pelt": 1}}'),
    (2, 'bear', '{"diet": "omnivore", "temp_min_c": -15, "temp_max_c": 15, "group": [1, 1], "senses": 2,
        "temper": "bold", "active": "day", "minutes_per_cell": 9, "biomes": {"Taiga": 2},
        "loot": {"pelt": 2, "meat": 70}}');
    INSERT INTO game.languages (id, name, code) VALUES (1, 'French', 'fr') ON CONFLICT DO NOTHING;
    INSERT INTO game.translations (entity_type, entity_id, language_id, field, value)
    VALUES ('species', 1, 1, 'name', 'Loup'), ('species', 2, 1, 'name', 'Ours');
    INSERT INTO units.professions (id, slug, name) VALUES (0, 'unknown', 'Unknown') ON CONFLICT DO NOTHING;
    INSERT INTO game.players (id, family_name, language_id, origin_location) VALUES (5, 'Ormes', 1, '');
    INSERT INTO units.units (id, player_id, is_lord, first_name, last_name, current_cell_q, current_cell_r,
        current_chunk_x, current_chunk_y, profession_id, born_at)
    VALUES (1, 5, true, 'Ana', 'Ormes', 400, 0, 0, 0, 0, now() - interval '500 days');
    INSERT INTO units.units (id, first_name, last_name, current_cell_q, current_cell_r, current_chunk_x,
        current_chunk_y, profession_id, born_at)
    SELECT id, name, 'Ormes', q, 5, 0, 0, 0, now() - interval '500 days'
    FROM (VALUES (2, 'Bo', 14), (3, 'Cleo', 14), (4, 'Dan', 300)) AS t (id, name, q);
    INSERT INTO units.unit_base_stats (unit_id, vigor, dexterity, perception, mind, will, presence)
    SELECT id, 13, 13, 12, 11, 13, 11 FROM units.units;
    INSERT INTO units.unit_derived_stats (unit_id) SELECT id FROM units.units;
    UPDATE units.skills SET stats = '{mind,perception}' WHERE slug = 'medicine';
    INSERT INTO units.unit_skills (unit_id, skill_id, hours, best_hours)
    SELECT 4, id, 100000, 100000 FROM units.skills WHERE slug = 'medicine';
    INSERT INTO organizations.organization_types (id, name, category) VALUES (1, 'Hamlet', 'territorial')
    ON CONFLICT DO NOTHING;
    INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id) VALUES (1, 'A', 1, 1);
    INSERT INTO organizations.members (organization_id, unit_id) VALUES (1, 2), (1, 3), (1, 4);
    INSERT INTO resources.item_types (id, name) VALUES (1, 'Thing') ON CONFLICT DO NOTHING;
    INSERT INTO resources.equipment_slots (id, name)
    VALUES (1, 'Head'), (2, 'Chest'), (6, 'MainHand'), (7, 'OffHand') ON CONFLICT DO NOTHING;
    INSERT INTO resources.items (id, slug, name, item_type_id, wear_class, wear_material, description) VALUES
    (4, 'meat', 'Meat', 1, NULL, NULL, ''), (250, 'pelt', 'Pelt', 1, NULL, NULL, ''),
    (30, 'ironSword', 'Sword', 1, 'weapon', 'iron', ''), (33, 'torch', 'Torch', 1, 'tool', 'wood', ''),
    (41, 'leatherChest', 'Chest', 1, 'armor', 'leather', '');
    INSERT INTO resources.item_instances (id, item_id, quantity, quality, owner_unit_id)
    OVERRIDING SYSTEM VALUE
    VALUES (501, 30, 1, 60, 1), (502, 41, 1, 60, 1), (503, 33, 1, 60, 1);
    INSERT INTO units.unit_equipment (unit_id, equipment_slot_id, item_instance_id) VALUES (2, 6, 501), (2, 2, 502);"#;

/// Short, but those of a choice: a test answers, or waits for the next step.
fn clocks() -> Clocks {
    Clocks {
        offer: Duration::from_secs(20),
        choose: Duration::from_secs(20),
        react: Duration::from_secs(20),
        slack: Duration::ZERO,
        second: Duration::ZERO,
        back: Duration::ZERO,
    }
}

async fn fights(pool: &PgPool, clocks: Clocks) -> (Arc<Fights>, Heard) {
    // What goes wrong in a task is only told.
    let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::WARN).with_test_writer().try_init();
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
    (Arc::new(Fights::new(Arc::new(people), clocks)), Heard { bridge, waiting: Mutex::default() })
}

fn met(species: i16, people: &[u64], pack: u16) -> Deed {
    let meeting = if species == WOLF { Meeting::TheyFollow } else { Meeting::ItStandsUp };
    let until = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    Deed::Met {
        species, meeting, stress: 14.0, player: PLAYER, people: people.into(), until, cell: CELL, distance: 1, pack,
    }
}

async fn number(pool: &PgPool, query: &str) -> i64 {
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

const RUNNING: &str = "SELECT count(*) FROM combat.fights WHERE ended_at IS NULL";
const OVER: &str = "SELECT count(*) FROM combat.fights WHERE ended_at IS NOT NULL";

async fn wait(pool: &PgPool, query: &str, wanted: i64) {
    for _ in 0..1000 {
        if number(pool, query).await == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{query} is not {wanted}");
}

/// What the server says, in order.
struct Heard {
    bridge: NetworkBridge,
    waiting: Mutex<VecDeque<BridgeEvent>>,
}

impl Heard {
    fn pop(&self) -> Option<BridgeEvent> {
        let mut waiting = self.waiting.lock().unwrap();
        waiting.extend(self.bridge.drain());
        waiting.pop_front()
    }
}

/// The next event that `wanted` takes.
#[track_caller]
fn next<T>(bridge: &Heard, wanted: impl Fn(BridgeEvent) -> Option<T>) -> impl Future<Output = T> {
    let from = std::panic::Location::caller();
    next_from(bridge, wanted, from)
}

async fn next_from<T>(
    bridge: &Heard,
    wanted: impl Fn(BridgeEvent) -> Option<T>,
    from: &std::panic::Location<'_>,
) -> T {
    for _ in 0..1000 {
        while let Some(event) = bridge.pop() {
            if let Some(found) = wanted(event) {
                return found;
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("nothing came for {from}");
}

#[track_caller]
fn stage(bridge: &Heard, wanted: impl Fn(&Stage) -> bool) -> impl Future<Output = FightMsg> {
    next(bridge, move |event| match event {
        BridgeEvent::SendFight { player_id: PLAYER, fight } if wanted(&fight.stage) => Some(fight),
        _ => None,
    })
}

fn told(event: BridgeEvent) -> Option<String> {
    match event {
        BridgeEvent::SendActionError { player_id: PLAYER, reason } => Some(reason),
        _ => None,
    }
}

#[tokio::test]
async fn a_fight_without_the_player_leaves_its_marks_and_is_told_once() {
    on_new_database("fights_away", "", |pool| async move {
        sqlx::raw_sql(PEOPLE).execute(&pool).await.unwrap();
        let (fights, bridge) = fights(&pool, clocks()).await;
        let (mut won, mut lost, mut fought) = (0, 0, 0);
        // Until each end was seen: who wins is up to the dice.
        while won == 0 || lost == 0 {
            assert!(fought < 60, "{won} won, {lost} lost");
            let pelts = "SELECT coalesce(sum(quantity), 0) FROM resources.item_instances WHERE item_id = 250";
            let had = number(&pool, pelts).await;
            // Nobody is tired of it.
            let rested = "UPDATE units.unit_derived_stats SET stress = 10, fatigue = 0, resting = false";
            sqlx::raw_sql(rested).execute(&pool).await.unwrap();
            // The first ones in good health, then close to falling.
            if fought >= 4 {
                let weak = "INSERT INTO combat.wounds (unit_id, severity, lost, cause, heals_at)
                            SELECT id, 'medium', 0.9, 'wolf', now() + interval '10 days' FROM units.units WHERE id IN (2, 3)";
                sqlx::raw_sql(weak).execute(&pool).await.unwrap();
            }
            let before = number(&pool, "SELECT count(*) FROM combat.wounds").await;
            fights.meet(met(WOLF, &[2, 3], 5)).await;
            fought += 1;
            wait(&pool, OVER, fought).await;

            let report: serde_json::Value =
                sqlx::query_scalar("SELECT result FROM combat.fights ORDER BY id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
            let report: Vec<String> = serde_json::from_value(report).unwrap();
            let outcomes: Vec<(i64, String)> = sqlx::query_as(
                "SELECT unit_id, outcome FROM combat.fighters
                 WHERE fight_id = (SELECT max(id) FROM combat.fights) ORDER BY unit_id",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            let has = |what: &str| outcomes.iter().filter(|(_, outcome)| outcome == what).count() as i64;
            assert_eq!(outcomes.len(), 2);
            let victory = report[0].contains("vaincu") || report[0].contains("mis en fuite");
            assert!(victory || has("won") == 0, "{report:?} {outcomes:?}");
            let wounds = number(&pool, "SELECT count(*) FROM combat.wounds").await - before;
            let said = report.iter().filter(|line| line.contains("blessure")).count() as i64;
            assert_eq!(wounds, said, "{report:?}");
            assert!(has("down") <= wounds, "whoever fell is wounded: {report:?} {outcomes:?}");
            if victory {
                won += 1;
                let killed = report[0].contains("vaincu");
                assert_eq!(number(&pool, pelts).await > had, killed, "{report:?}");
            } else {
                lost += 1;
                assert_eq!(number(&pool, pelts).await, had);
            }
            let stressed = "SELECT count(*) FROM units.unit_derived_stats d JOIN units.units u ON u.id = d.unit_id
                            WHERE u.id IN (2, 3) AND u.died_at IS NULL AND d.stress > 10.5";
            assert_eq!(number(&pool, stressed).await, 2 - has("dead"));
            if has("dead") > 0 {
                // Someone else comes in their place, as if nothing had happened.
                let dead = "SELECT count(*) FROM units.units WHERE id IN (2, 3) AND died_at IS NOT NULL
                            AND current_cell_q IS NULL";
                assert_eq!(number(&pool, dead).await, has("dead"));
                sqlx::raw_sql(
                    "UPDATE units.units SET died_at = NULL, current_cell_q = 14, current_cell_r = 5 WHERE id IN (2, 3);
                     INSERT INTO organizations.members (organization_id, unit_id) VALUES (1, 2), (1, 3)
                     ON CONFLICT DO NOTHING;",
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            // They heal before the next one.
            let heal = "UPDATE combat.wounds SET got_at = now() - interval '2 days', heals_at = now() - interval '1 day'";
            sqlx::raw_sql(heal).execute(&pool).await.unwrap();
        }
        let alone = "SELECT count(*) FROM combat.wounds WHERE healed_by IS DISTINCT FROM 4 AND lost <> 0.9";
        assert_eq!(number(&pool, alone).await, 0, "Dan cares for everyone");
        let worn = "SELECT count(*) FROM resources.item_instances WHERE id IN (501, 502) AND condition < 100";
        assert_eq!(number(&pool, worn).await, 2);
        let stories = load_stories(&mut pool.acquire().await.unwrap(), &[2, 3], 50).await.unwrap();
        let lines = stories.iter().filter(|(_, memory)| matches!(memory.event, LifeEvent::Fight { .. }));
        assert!(lines.count() > 0);

        fights.watch(PLAYER).await;
        for _ in 0..fought {
            let reason = next(&bridge, told).await;
            assert!(reason.contains("loup"), "{reason}");
        }
        fights.leave(PLAYER).await;
        fights.watch(PLAYER).await;
        assert!(bridge.pop().is_none());
    })
    .await;
}

#[tokio::test]
async fn a_player_goes_home_or_fights_by_turns() {
    on_new_database("fights_turns", "", |pool| async move {
        sqlx::raw_sql(PEOPLE).execute(&pool).await.unwrap();
        let (fights, bridge) = fights(&pool, clocks()).await;
        fights.watch(PLAYER).await;
        let choose = |id, choice| fights.hear(PLAYER, FightChoiceMsg { id, choice });

        // Home: no fight, one message.
        fights.meet(met(WOLF, &[2, 3], 5)).await;
        let offer = stage(&bridge, |stage| matches!(stage, Stage::Offer { fights: true, .. })).await;
        assert_eq!(offer.fighters.len(), 4, "one wolf for each person");
        choose(offer.id, Choice::Leave).await;
        assert!(next(&bridge, told).await.contains("rentrent"));
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.fights").await, 0);

        // A bear does not attack those who step back, whether the player is here or not.
        fights.leave(PLAYER).await;
        fights.meet(met(BEAR, &[2], 1)).await;
        assert!(next(&bridge, told).await.contains("se dresse"));
        fights.watch(PLAYER).await;

        // By turns: everyone has an order, and the turn is played without waiting for the clock.
        fights.meet(met(WOLF, &[2, 3], 5)).await;
        let offer = stage(&bridge, |stage| matches!(stage, Stage::Offer { .. })).await;
        // Another player has no say.
        fights.hear(6, FightChoiceMsg { id: offer.id, choice: Choice::Leave }).await;
        choose(offer.id, Choice::Turns(true)).await;
        let first = stage(&bridge, |stage| matches!(stage, Stage::Choose { .. })).await;
        assert_eq!(first.turn, 0);
        let Stage::Choose { who, .. } = &first.stage else { unreachable!() };
        assert!(who.iter().all(|(_, actions, chosen)| !chosen && !actions.contains(&Action::Yield)));
        assert!(!who.is_empty());

        // In a fight, nobody works, leaves, changes arms nor meets anyone else.
        assert_eq!(who_fights(&pool, &[1, 4]).await.unwrap(), None);
        assert!(who_fights(&pool, &[2, 3]).await.unwrap().is_some());
        assert!(outsiders(&pool).await.unwrap().iter().all(|one| one.id != 2 && one.id != 3));
        fights.people.equip(PLAYER, EquipItemMsg { unit_id: 2, slot: EquipmentSlotEnum::MainHand, instance_id: None }).await;
        assert!(next(&bridge, told).await.contains("se bat"));
        fights.meet(met(WOLF, &[2, 3], 5)).await;

        for (by, ..) in who {
            choose(offer.id, Choice::Order { by: *by, action: Action::Guard, target: None }).await;
        }
        let mut msg = stage(&bridge, |stage| matches!(stage, Stage::React { .. } | Stage::Choose { who: _, .. })).await;
        let mut turns = 0;
        while msg.turn < 2 {
            match &msg.stage {
                Stage::React { on, choices, .. } => {
                    assert!(choices.iter().all(|(_, odds)| (0.0..=1.0).contains(odds)));
                    let reaction = choices.first().map_or(Reaction::Brace, |(reaction, _)| *reaction);
                    choose(offer.id, Choice::React { on: *on, reaction }).await;
                }
                Stage::Choose { who, .. } => {
                    let guard = who.iter().filter(|(.., chosen)| !chosen);
                    for (by, ..) in guard {
                        choose(offer.id, Choice::Order { by: *by, action: Action::Guard, target: None }).await;
                    }
                }
                Stage::Over { .. } => break,
                _ => {}
            }
            turns += 1;
            assert!(turns < 200, "{msg:?}");
            msg = stage(&bridge, |_| true).await;
        }
        // Without waiting any more: the fight goes to its end, and everyone is free.
        choose(offer.id, Choice::Turns(false)).await;
        if !matches!(msg.stage, Stage::Over { .. }) {
            msg = stage(&bridge, |stage| matches!(stage, Stage::Over { .. })).await;
        }
        let Stage::Over { report, .. } = &msg.stage else { unreachable!() };
        assert!(!report.is_empty());
        assert_eq!(number(&pool, OVER).await, 1, "the same people were not in two fights");
        assert_eq!(who_fights(&pool, &[2, 3]).await.unwrap(), None);
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.fights WHERE NOT told").await, 0);
    })
    .await;
}

#[tokio::test]
async fn a_fight_goes_on_after_a_stop_and_always_ends() {
    on_new_database("fights_stop", "", |pool| async move {
        sqlx::raw_sql(PEOPLE).execute(&pool).await.unwrap();
        let (first, bridge) = fights(&pool, clocks()).await;
        first.watch(PLAYER).await;
        first.meet(met(WOLF, &[2, 3], 5)).await;
        let offer = stage(&bridge, |stage| matches!(stage, Stage::Offer { .. })).await;
        first.hear(PLAYER, FightChoiceMsg { id: offer.id, choice: Choice::Turns(true) }).await;
        stage(&bridge, |stage| matches!(stage, Stage::Choose { .. })).await;
        assert_eq!(number(&pool, RUNNING).await, 1);

        // The first server waits for an order that never comes: as good as stopped.
        let (second, _) = fights(&pool, clocks()).await;
        assert_eq!(second.resume().await.unwrap(), 1);
        wait(&pool, RUNNING, 0).await;
        assert_eq!(who_fights(&pool, &[2, 3]).await.unwrap(), None);
        assert!(number(&pool, "SELECT count(*) FROM combat.turns").await > 0);

        // What this server cannot read frees them, and hurts nobody.
        let wounds = number(&pool, "SELECT count(*) FROM combat.wounds").await;
        sqlx::raw_sql(
            "INSERT INTO combat.fights (kind, player_id, seed, cell_q, cell_r, state) VALUES ('beast', 5, 1, 14, 5, '{}');
             INSERT INTO combat.fighters (fight_id, unit_id, side) SELECT max(id), 4, 0 FROM combat.fights;",
        )
        .execute(&pool)
        .await
        .unwrap();
        second.resume().await.unwrap();
        assert_eq!(number(&pool, RUNNING).await, 0);
        assert_eq!(who_fights(&pool, &[4]).await.unwrap(), None);
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.wounds").await, wounds);
    })
    .await;
}

#[tokio::test]
async fn torches_wounds_and_stances_are_known() {
    on_new_database("fights_people", "", |pool| async move {
        sqlx::raw_sql(PEOPLE).execute(&pool).await.unwrap();
        let out = outsiders(&pool).await.unwrap();
        assert!(out.iter().all(|one| !one.torch) && out.iter().any(|one| one.id == 3));
        let light = "INSERT INTO units.unit_equipment (unit_id, equipment_slot_id, item_instance_id) VALUES (3, 7, 503)";
        sqlx::raw_sql(light).execute(&pool).await.unwrap();
        let out = outsiders(&pool).await.unwrap();
        assert_eq!(out.iter().filter(|one| one.torch).map(|one| one.id).collect::<Vec<_>>(), [3]);

        let (fights, bridge) = fights(&pool, clocks()).await;
        let stance = Stance { posture: Posture::Protector, reaction: Some(Reaction::Dodge) };
        fights.people.set_stance(PLAYER, SetStanceMsg { unit_id: 3, stance }).await;
        fights.people.set_stance(6, SetStanceMsg { unit_id: 2, stance }).await;
        sqlx::raw_sql(
            "INSERT INTO combat.wounds (unit_id, severity, lost, cause, got_at, heals_at) VALUES
             (2, 'severe', 0.8, 'wolf', now() - interval '10 days', now() + interval '10 days'),
             (3, 'light', 0.2, 'bear', now() - interval '1 day', now() + interval '1 day')",
        )
        .execute(&pool)
        .await
        .unwrap();
        // In bed, nobody meets wolves.
        assert!(outsiders(&pool).await.unwrap().iter().all(|one| one.id != 2));
        fights.people.show_people(PLAYER, &[2, 3]).await;
        let people = next(&bridge, |event| match event {
            BridgeEvent::SendPeople { people, .. } if people.people.len() == 2 => Some(people.people),
            _ => None,
        })
        .await;
        assert_eq!(people[0].stance, Stance::default());
        assert_eq!(people[1].stance, stance);
        let wound = people[0].wound.as_ref().unwrap();
        assert_eq!((wound.cause.as_str(), wound.heals_in / 86_400), ("wolf", 9));
    })
    .await;
}
