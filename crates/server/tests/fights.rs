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
use server::database::tables::{ground_around, load_stories, outsiders, who_fights};
use server::dev::DevConfig;
use server::fights::{Clocks, Fights};
use server::networking::server::bridge::{BridgeEvent, NetworkBridge, create_bridge};
use server::wildlife::Deed;
use server::world::resources::YmirMap;
use server::world::systems::{build_ymir_globals, setup_grid_config};
use shared::protocol::messages::EquipItemMsg;
use shared::{EquipmentSlotEnum, GameState};
use shared::combat::{Action, GroupOrder, Posture, Reaction};
use shared::grid::GridCell;
use shared::protocol::combat::{
    BattleMsg, BattleStage, Choice, FightChoiceMsg, FightMsg, SetStanceMsg, SetTroopMsg, Stage, Stance, Troop,
};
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
        battle: Duration::from_secs(20),
        group: Duration::ZERO,
        most: Duration::from_secs(20),
        challenge: Duration::from_secs(20),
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
        assert!(std::iter::from_fn(|| bridge.pop()).all(|event| told(event).is_none()));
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

const RIVAL: u64 = 6;

/// Hugues, the lord of another player, next to Ana. Both are at the same place as Bo.
const LORDS: &str = "
    INSERT INTO game.players (id, family_name, language_id, origin_location) VALUES (6, 'Valmont', 1, '');
    INSERT INTO units.units (id, player_id, is_lord, first_name, last_name, current_cell_q, current_cell_r,
        current_chunk_x, current_chunk_y, profession_id, born_at)
    VALUES (9, 6, true, 'Hugues', 'Valmont', 14, 6, 0, 0, 0, now() - interval '500 days');
    INSERT INTO units.unit_base_stats (unit_id, vigor, dexterity, perception, mind, will, presence)
    VALUES (9, 13, 13, 12, 11, 13, 11);
    INSERT INTO units.unit_derived_stats (unit_id) VALUES (9);
    UPDATE units.units SET current_cell_q = 14, current_cell_r = 5 WHERE id = 1;";

/// The next thing that one of the two players learns.
async fn either(bridge: &Heard) -> (u64, FightMsg) {
    next(bridge, |event| match event {
        BridgeEvent::SendFight { player_id, fight } => Some((player_id, fight)),
        _ => None,
    })
    .await
}

/// What both learn at once, in the order of the sides.
async fn both(bridge: &Heard) -> [FightMsg; 2] {
    let (one, first) = either(bridge).await;
    let (other, second) = either(bridge).await;
    assert_eq!((one, other), (PLAYER, RIVAL));
    [first, second]
}

/// Nothing more is said to anyone for a while.
async fn silence(bridge: &Heard) {
    tokio::time::sleep(Duration::from_millis(100)).await;
    while let Some(event) = bridge.pop() {
        if let BridgeEvent::SendFight { player_id, fight } = event {
            panic!("player {player_id} learns {fight:?}");
        }
    }
}

#[tokio::test]
async fn a_duel_is_chosen_in_secret_and_kills_nobody() {
    on_new_database("duel", "", |pool| async move {
        sqlx::raw_sql(PEOPLE).execute(&pool).await.unwrap();
        sqlx::raw_sql(LORDS).execute(&pool).await.unwrap();
        let (fights, bridge) = fights(&pool, clocks()).await;
        fights.watch(PLAYER).await;
        fights.challenge(PLAYER, RIVAL).await;
        assert!(next(&bridge, told).await.contains("n'est pas là"));
        fights.watch(RIVAL).await;
        fights.challenge(PLAYER, PLAYER).await;
        assert!(next(&bridge, told).await.contains("lui-même"));
        let far = |r: i32| format!("UPDATE units.units SET current_cell_r = {r} WHERE id = 9");
        sqlx::raw_sql(&far(7)).execute(&pool).await.unwrap();
        fights.challenge(PLAYER, RIVAL).await;
        assert!(next(&bridge, told).await.contains("trop loin"));
        sqlx::raw_sql(&far(6)).execute(&pool).await.unwrap();

        // Refused: nothing happened.
        fights.challenge(PLAYER, RIVAL).await;
        let [offer, _] = both(&bridge).await;
        assert!(matches!(offer.stage, Stage::Challenge { by: 0, .. }));
        fights.challenge(PLAYER, RIVAL).await;
        assert!(next(&bridge, told).await.contains("déjà un combat"));
        // The one who defies cannot accept in the place of the other.
        fights.hear(PLAYER, FightChoiceMsg { id: offer.id, choice: Choice::Turns(true) }).await;
        assert!(matches!(either(&bridge).await, (PLAYER, FightMsg { stage: Stage::Challenge { .. }, .. })));
        fights.hear(RIVAL, FightChoiceMsg { id: offer.id, choice: Choice::Leave }).await;
        either(&bridge).await;
        assert!(both(&bridge).await.iter().all(|one| matches!(one.stage, Stage::Over { won: false, .. })));
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.fights").await, 0);

        fights.challenge(PLAYER, RIVAL).await;
        let id = both(&bridge).await[0].id;
        fights.hear(RIVAL, FightChoiceMsg { id, choice: Choice::Turns(true) }).await;
        either(&bridge).await;

        let say = |player, choice| fights.hear(player, FightChoiceMsg { id, choice });
        // Out of breath, one has to wait.
        let blow = |by: usize, view: &FightMsg| {
            let Stage::Choose { who, .. } = &view.stage else { panic!("{view:?}") };
            let strikes = who[0].1.contains(&Action::Strike);
            Choice::Order { by, action: if strikes { Action::Strike } else { Action::Guard }, target: None }
        };
        let mut blows = 0;
        let end = loop {
            let views = both(&bridge).await;
            for (side, view) in views.iter().enumerate() {
                let duel = view.duel.as_ref().unwrap();
                assert_eq!((duel.mine, duel.lords.len()), (side, 2));
                assert!(view.fighters[side].habit.is_some() && view.fighters[1 - side].habit.is_none());
            }
            match &views[0].stage {
                Stage::Choose { .. } => {
                    for (side, view) in views.iter().enumerate() {
                        let Stage::Choose { who, .. } = &view.stage else { panic!("{view:?}") };
                        assert!(who.len() == 1 && who[0].0 == side && who[0].1.contains(&Action::Yield));
                    }
                    // No one chooses for the other.
                    say(RIVAL, blow(0, &views[0])).await;
                    assert!(matches!(&either(&bridge).await, (RIVAL, FightMsg { stage: Stage::Choose { who, .. }, .. }) if !who[0].2));
                    say(PLAYER, blow(0, &views[0])).await;
                    let (told, view) = either(&bridge).await;
                    assert!(told == PLAYER && matches!(&view.stage, Stage::Choose { who, .. } if who[0].2));
                    // The other learns nothing, not even that it is done.
                    silence(&bridge).await;
                    say(RIVAL, blow(1, &views[1])).await;
                    assert_eq!(either(&bridge).await.0, RIVAL);
                }
                Stage::React { on, .. } | Stage::Watch { on, .. } => {
                    blows += 1;
                    let (struck, on) = (*on, *on);
                    assert!(matches!(&views[struck].stage, Stage::React { choices, .. } if !choices.is_empty()));
                    assert!(matches!(&views[1 - struck].stage, Stage::Watch { .. }));
                    let player = [PLAYER, RIVAL][struck];
                    say([RIVAL, PLAYER][struck], Choice::React { on, reaction: Reaction::Dodge }).await;
                    assert_eq!(either(&bridge).await.0, [RIVAL, PLAYER][struck]);
                    silence(&bridge).await;
                    say(player, Choice::React { on, reaction: Reaction::Brace }).await;
                    assert_eq!(either(&bridge).await.0, player);
                }
                Stage::Over { .. } => break views,
                other => panic!("{other:?}"),
            }
        };
        assert!(blows > 2);
        let won = end.iter().map(|one| matches!(one.stage, Stage::Over { won: true, .. })).filter(|won| *won).count();
        assert_eq!(won, 1);
        let Stage::Over { report, .. } = &end[0].stage else { unreachable!() };
        assert!(report[0].contains("a gagné son duel"), "{report:?}");
        for one in &end[0].fighters {
            assert!(f64::from(one.life) >= 0.2 * f64::from(one.max_life));
        }
        let worse = "SELECT count(*) FROM combat.wounds WHERE severity <> 'light' OR lost > 0.55 OR cause <> 'duel'";
        assert_eq!(number(&pool, worse).await, 0);
        assert!(number(&pool, "SELECT count(*) FROM combat.wounds").await > 0);
        assert_eq!(who_fights(&pool, &[1, 9]).await.unwrap(), None);
        let stories = load_stories(&mut pool.acquire().await.unwrap(), &[1, 9], 5).await.unwrap();
        assert_eq!(stories.iter().filter(|(_, one)| matches!(one.event, LifeEvent::Duel { .. })).count(), 2);

        // Whoever yields has lost, and is not hurt by it.
        sqlx::raw_sql("UPDATE combat.wounds SET got_at = now() - interval '2 days', heals_at = now() - interval '1 day'")
            .execute(&pool)
            .await
            .unwrap();
        let wounds = number(&pool, "SELECT count(*) FROM combat.wounds").await;
        fights.challenge(RIVAL, PLAYER).await;
        // This time the rival is the first side.
        let id = either(&bridge).await.1.id;
        either(&bridge).await;
        fights.hear(PLAYER, FightChoiceMsg { id, choice: Choice::Turns(true) }).await;
        stage(&bridge, |stage| matches!(stage, Stage::Choose { .. })).await;
        for (player, by, action) in [(RIVAL, 0, Action::Guard), (PLAYER, 1, Action::Yield)] {
            fights.hear(player, FightChoiceMsg { id, choice: Choice::Order { by, action, target: None } }).await;
        }
        let over = stage(&bridge, |stage| matches!(stage, Stage::Over { .. })).await;
        let Stage::Over { won: false, report } = &over.stage else { panic!("{over:?}") };
        assert!(report.len() == 1 && report[0].contains("Ana s'est rendu"), "{report:?}");
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.wounds").await, wounds);
    })
    .await;
}

#[tokio::test]
async fn a_duel_goes_on_without_those_who_leave() {
    on_new_database("duel_alone", "", |pool| async move {
        sqlx::raw_sql(PEOPLE).execute(&pool).await.unwrap();
        sqlx::raw_sql(LORDS).execute(&pool).await.unwrap();
        let (first, bridge) = fights(&pool, clocks()).await;
        first.watch(PLAYER).await;
        first.watch(RIVAL).await;
        first.challenge(PLAYER, RIVAL).await;
        let id = both(&bridge).await[0].id;
        first.hear(RIVAL, FightChoiceMsg { id, choice: Choice::Turns(true) }).await;
        either(&bridge).await;
        both(&bridge).await;

        // Hugues leaves: his stance goes on, and Ana waits for nobody.
        first.leave(RIVAL).await;
        let strike = Choice::Order { by: 0, action: Action::Strike, target: None };
        first.hear(PLAYER, FightChoiceMsg { id, choice: strike }).await;
        let view = stage(&bridge, |stage| matches!(stage, Stage::React { .. } | Stage::Choose { .. })).await;
        let view = match view.turn {
            0 => stage(&bridge, |stage| !matches!(stage, Stage::Choose { .. })).await,
            _ => view,
        };
        assert!(!view.log.is_empty() || matches!(view.stage, Stage::React { .. }), "{view:?}");
        if let Stage::React { on, .. } = view.stage {
            first.hear(PLAYER, FightChoiceMsg { id, choice: Choice::React { on, reaction: Reaction::Brace } }).await;
        }

        // The server stops. Nobody comes back: it ends by itself, and each of them learns it once.
        let (second, bridge) = fights(&pool, clocks()).await;
        assert_eq!(second.resume().await.unwrap(), 1);
        wait(&pool, RUNNING, 0).await;
        assert_eq!(who_fights(&pool, &[1, 9]).await.unwrap(), None);
        for player in [PLAYER, RIVAL] {
            for times in [1, 0] {
                second.watch(player).await;
                second.leave(player).await;
                let mut told = 0;
                while let Some(event) = bridge.pop() {
                    let BridgeEvent::SendActionError { player_id, reason } = event else { continue };
                    assert!(player_id == player && reason.contains("duel"), "{reason}");
                    told += 1;
                }
                assert_eq!(told, times);
            }
        }
    })
    .await;
}

/// Twelve people around Ana, twelve others around Hugues, five cells further. 101 is a child.
const CROWDS: &str = "
    UPDATE units.units SET current_cell_q = 19, current_cell_r = 5 WHERE id = 9;
    INSERT INTO units.units (id, first_name, last_name, current_cell_q, current_cell_r, current_chunk_x,
        current_chunk_y, profession_id, born_at)
    SELECT id, 'P' || id, 'Gens', CASE WHEN id < 200 THEN 14 ELSE 19 END, 5, 0, 0, 0,
           now() - CASE WHEN id = 101 THEN interval '10 days' ELSE interval '500 days' END
    FROM (SELECT generate_series(101, 113) AS id UNION SELECT generate_series(202, 213)) t;
    INSERT INTO units.unit_base_stats (unit_id, vigor, dexterity, perception, mind, will, presence)
    SELECT id, 13, 13, 12, 11, 13, 14 FROM units.units WHERE id > 100;
    INSERT INTO units.unit_derived_stats (unit_id) SELECT id FROM units.units WHERE id > 100;
    INSERT INTO organizations.organizations (id, name, organization_type_id, leader_unit_id) VALUES (2, 'B', 1, 9);
    INSERT INTO organizations.members (organization_id, unit_id)
    SELECT CASE WHEN id < 200 THEN 1 ELSE 2 END, id FROM units.units WHERE id > 100;";

fn some_people(from: u64, count: u64) -> Vec<u64> {
    (from..from + count).collect()
}

async fn troops(bridge: &Heard) -> Vec<Troop> {
    next(bridge, |event| match event {
        BridgeEvent::SendTroops { troops, .. } => Some(troops.0),
        _ => None,
    })
    .await
}

async fn battle(bridge: &Heard) -> (u64, BattleMsg) {
    next(bridge, |event| match event {
        BridgeEvent::SendBattle { player_id, battle } => Some((player_id, battle)),
        _ => None,
    })
    .await
}

async fn both_sides(bridge: &Heard) -> [BattleMsg; 2] {
    let (one, first) = battle(bridge).await;
    let (other, second) = battle(bridge).await;
    assert_eq!((one, other), (PLAYER, RIVAL));
    [first, second]
}

/// Ana and Hugues, with two groups and one.
async fn crowds(pool: &PgPool, clocks: Clocks) -> (Arc<Fights>, Heard) {
    for query in [PEOPLE, LORDS, CROWDS] {
        sqlx::raw_sql(query).execute(pool).await.unwrap();
    }
    let (fights, bridge) = fights(pool, clocks).await;
    for player in [PLAYER, RIVAL] {
        fights.watch(player).await;
    }
    for (player, from, count) in [(PLAYER, 102, 9), (PLAYER, 111, 3), (RIVAL, 202, 12)] {
        let asked = SetTroopMsg { id: None, officer: Some(from), members: some_people(from, count) };
        fights.people.set_troop(player, asked).await;
    }
    (fights, bridge)
}

async fn call(fights: &Arc<Fights>, bridge: &Heard) -> u64 {
    fights.call_to_battle(PLAYER, RIVAL).await;
    let id = both_sides(bridge).await[0].id;
    fights.hear(RIVAL, FightChoiceMsg { id, choice: Choice::Turns(true) }).await;
    battle(bridge).await;
    id
}

#[tokio::test]
async fn groups_are_made_of_the_people_of_the_domain() {
    on_new_database("troops", "", |pool| async move {
        let (fights, bridge) = crowds(&pool, clocks()).await;
        let set = |id, officer, members: &[u64]| {
            fights.people.set_troop(PLAYER, SetTroopMsg { id, officer, members: members.into() })
        };
        let mine = std::iter::from_fn(|| bridge.pop()).filter_map(|event| match event {
            BridgeEvent::SendTroops { player_id: PLAYER, troops } => Some(troops.0),
            _ => None,
        });
        let now = mine.last().unwrap();
        assert_eq!(now.iter().map(|one| one.members.len()).collect::<Vec<_>>(), [9, 3]);
        assert_eq!(now[0].officer, Some(102));
        // Neither a child, nor the lord, nor the people of someone else.
        for (wrong, why) in [(101, "trop jeune"), (1, "domaine"), (202, "domaine")] {
            set(None, None, &[wrong]).await;
            assert!(next(&bridge, told).await.contains(why));
            assert_eq!(troops(&bridge).await, now);
        }
        // Whoever joins a group leaves theirs, an officer too.
        set(Some(now[1].id), Some(111), &[102, 111, 112]).await;
        let then = troops(&bridge).await;
        assert_eq!((then[0].officer, then[0].members.len()), (None, 8));
        assert_eq!(then[1].members, [102, 111, 112]);
        set(Some(now[1].id), None, &[]).await;
        assert_eq!(troops(&bridge).await.len(), 1);
        // The group of another player stays theirs.
        let theirs = number(&pool, "SELECT id FROM combat.groups WHERE player_id = 6").await as u64;
        set(Some(theirs), None, &[103]).await;
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.group_members WHERE unit_id > 200").await, 12);
    })
    .await;
}

#[tokio::test]
async fn a_battle_is_chosen_in_secret_and_leaves_its_toll() {
    on_new_database("battle", "", |pool| async move {
        let (fights, bridge) = crowds(&pool, clocks()).await;
        let id = call(&fights, &bridge).await;
        let say = |player, choice| fights.hear(player, FightChoiceMsg { id, choice });
        let mut reactions = 0;
        let end = loop {
            let views = both_sides(&bridge).await;
            for (side, view) in views.iter().enumerate() {
                assert_eq!((usize::from(view.mine), view.groups.len()), (side, 3));
                // Nobody learns what the others will do.
                assert!(view.groups.iter().all(|one| one.ours.is_some() == (usize::from(one.side) == side)));
            }
            match &views[0].stage {
                BattleStage::Choose { .. } => {
                    if views[0].turn == 0 {
                        assert_eq!(number(&pool, "SELECT count(*) FROM combat.fighters WHERE outcome IS NULL").await, 26);
                        fights.people.set_troop(PLAYER, SetTroopMsg { id: None, officer: None, members: vec![102] }).await;
                        assert!(next(&bridge, told).await.contains("se bat"));
                        // The order of someone else does nothing.
                        say(RIVAL, Choice::Group { group: 0, order: GroupOrder::Charge, target: None }).await;
                        assert!(!battle(&bridge).await.1.groups[0].ours.iter().any(|one| one.chosen));
                        say(PLAYER, Choice::Beside(Some(0))).await;
                        assert!(battle(&bridge).await.1.groups[0].lord);
                    }
                    let active = |i: usize| views[0].groups[i].ours.as_ref().is_some_and(|one| !one.allowed.is_empty());
                    for group in (0..2).filter(|i| active(*i)) {
                        say(PLAYER, Choice::Group { group, order: GroupOrder::Charge, target: Some(2) }).await;
                        let (told, view) = battle(&bridge).await;
                        let ours = view.groups[group].ours.as_ref().unwrap();
                        assert!(told == PLAYER && ours.chosen && ours.target == Some(2), "{ours:?}");
                    }
                    say(PLAYER, Choice::Ready).await;
                    battle(&bridge).await;
                    silence(&bridge).await;
                    say(RIVAL, Choice::Ready).await;
                    battle(&bridge).await;
                }
                BattleStage::React { on, .. } | BattleStage::Watch { on, .. } => {
                    reactions += 1;
                    let side = usize::from(views[0].groups[*on].side);
                    assert!(matches!(&views[side].stage, BattleStage::React { choices, .. } if !choices.is_empty()));
                    assert!(matches!(&views[1 - side].stage, BattleStage::Watch { .. }));
                    let player = [PLAYER, RIVAL][side];
                    say(player, Choice::React { on: *on, reaction: Reaction::Brace }).await;
                    assert_eq!(battle(&bridge).await.0, player);
                }
                BattleStage::Over { .. } => break views,
                other => panic!("{other:?}"),
            }
        };
        assert!(reactions > 1);
        let BattleStage::Over { report, .. } = &end[0].stage else { unreachable!() };
        println!("{report:#?}");
        assert!(report.len() == 3 && report[1].starts_with("Ana : "), "{report:?}");
        // What the groups lost is what became of their people.
        let missing: u32 = end[0].groups.iter().map(|one| one.first - one.count.unwrap()).sum();
        let fates = "SELECT count(*) FROM combat.fighters WHERE unit_id > 100 AND outcome";
        let dead = number(&pool, &format!("{fates} = 'dead'")).await;
        let down = number(&pool, &format!("{fates} = 'down'")).await;
        assert!(missing > 0 && down > 0 && dead + down <= i64::from(missing));
        assert_eq!(number(&pool, "SELECT count(*) FROM units.units WHERE died_at IS NOT NULL").await, dead);
        assert_eq!(number(&pool, "SELECT count(*) FROM units.units WHERE id IN (1, 9) AND died_at IS NOT NULL").await, 0);
        let hurt = "SELECT count(*) FROM combat.wounds WHERE severity = 'medium' AND cause = 'battle' AND unit_id > 100";
        assert_eq!(number(&pool, hurt).await, down);
        assert_eq!(who_fights(&pool, &some_people(102, 12)).await.unwrap(), None);
        let stories = load_stories(&mut pool.acquire().await.unwrap(), &[1, 9], 5).await.unwrap();
        assert_eq!(stories.iter().filter(|(_, one)| matches!(one.event, LifeEvent::Battle { .. })).count(), 2);
        // The dead are in no group any more.
        fights.people.show_troops(PLAYER).await;
        let all: usize = troops(&bridge).await.iter().map(|one| one.members.len()).sum();
        let ours = "SELECT count(*) FROM units.units WHERE id BETWEEN 102 AND 113 AND died_at IS NULL";
        assert_eq!(all as i64, number(&pool, ours).await);
    })
    .await;
}

#[tokio::test]
async fn a_battle_is_refused_or_too_far() {
    on_new_database("battle_no", "", |pool| async move {
        let (fights, bridge) = crowds(&pool, clocks()).await;
        fights.call_to_battle(PLAYER, RIVAL).await;
        let id = both_sides(&bridge).await[0].id;
        fights.hear(RIVAL, FightChoiceMsg { id, choice: Choice::Leave }).await;
        battle(&bridge).await;
        assert!(both_sides(&bridge).await.iter().all(|one| matches!(one.stage, BattleStage::Over { .. })));
        assert_eq!(number(&pool, "SELECT count(*) FROM combat.fights").await, 0);
        for (wrong, why) in [
            ("UPDATE units.units SET current_cell_q = 30 WHERE id = 9 OR id > 200", "trop loin"),
            ("UPDATE units.units SET current_cell_q = 40 WHERE id BETWEEN 100 AND 200", "aucun groupe"),
        ] {
            sqlx::raw_sql(wrong).execute(&pool).await.unwrap();
            fights.call_to_battle(PLAYER, RIVAL).await;
            assert!(next(&bridge, told).await.contains(why));
        }
    })
    .await;
}

#[tokio::test]
async fn a_battle_goes_on_after_a_stop_without_its_players() {
    on_new_database("battle_stop", "", |pool| async move {
        let (first, bridge) = crowds(&pool, clocks()).await;
        call(&first, &bridge).await;
        both_sides(&bridge).await;
        let (second, _bridge) = fights(&pool, clocks()).await;
        assert_eq!(second.resume().await.unwrap(), 1);
        wait(&pool, RUNNING, 0).await;
        assert_eq!(who_fights(&pool, &some_people(102, 12)).await.unwrap(), None);
        assert!(number(&pool, "SELECT count(*) FROM combat.turns").await > 1);
        let reports = "SELECT count(*) FROM combat.fights WHERE kind = 'battle' AND NOT told AND NOT rival_told";
        assert_eq!(number(&pool, reports).await, 1);
    })
    .await;
}

#[tokio::test]
async fn raiders_come_on_real_ground() {
    on_new_database("raid", "", |pool| async move {
        let (fights, bridge) = crowds(&pool, clocks()).await;
        let raid = fights.clone();
        tokio::spawn(async move { raid.raid(PLAYER, 20).await });
        let view = battle(&bridge).await.1;
        assert!(matches!(view.stage, BattleStage::Choose { .. }));
        assert_eq!(view.groups.iter().filter(|one| one.side == 1).filter_map(|one| one.count).sum::<u32>(), 20);
        fights.leave(PLAYER).await;
        wait(&pool, RUNNING, 0).await;
        assert!(number(&pool, "SELECT count(*) FROM combat.fighters WHERE outcome IN ('down', 'fled', 'dead')").await > 0);
    })
    .await;
}

#[tokio::test]
async fn covers_are_what_is_really_on_the_cells() {
    on_new_database("covers", "", |pool| async move {
        sqlx::raw_sql(
            "INSERT INTO terrain.biome_types (id, name) SELECT id, 'B' || id FROM generate_series(0, 20) AS id
             ON CONFLICT DO NOTHING;
             INSERT INTO terrain.cells (q, r, biome_id, chunk_x, chunk_y, tree_density)
             SELECT q, 0, CASE WHEN q = 1 THEN 13 ELSE 5 END, 0, 0, CASE WHEN q = 2 THEN 0.8 WHEN q = 3 THEN 0.2 END
             FROM generate_series(0, 9) AS q;
             ALTER TABLE buildings.buildings_base DROP CONSTRAINT IF EXISTS buildings_base_category_id_fkey,
                 DROP CONSTRAINT IF EXISTS buildings_base_building_type_id_fkey;
             INSERT INTO buildings.buildings_base
                 (id, building_type_id, category_id, chunk_x, chunk_y, cell_q, cell_r, created_at, is_built)
             VALUES (1, 1110, 1, 0, 0, 4, 0, 0, true), (2, 240, 1, 0, 0, 5, 0, 0, true), (3, 240, 1, 0, 0, 7, 0, 0, false);
             INSERT INTO buildings.building_cells (building_id, cell_q, cell_r, x, y, angle, side, largest)
             VALUES (2, 5, 0, 0, 0, 0, 1, 0), (2, 6, 0, 0, 0, 0, 1, 0);
             INSERT INTO farming.fields (cell_q, cell_r, chunk_x, chunk_y, row_angle, fertility) VALUES (8, 0, 0, 0, 0, 50);",
        )
        .execute(&pool)
        .await
        .unwrap();
        let ground = ground_around(&mut pool.acquire().await.unwrap(), GridCell { q: 4, r: 0 }, 5).await.unwrap();
        let of = |q| ground.get(&GridCell { q, r: 0 }).map_or("", String::as_str);
        let wanted = ["", "water", "forest", "", "watchtower", "forge", "forge", "", "field", ""];
        assert_eq!((0..10).map(of).collect::<Vec<_>>(), wanted);
    })
    .await;
}
