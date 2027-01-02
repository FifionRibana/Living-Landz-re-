//! The battles against those of the reference, see `tests/data/groups.py`, then against the tables
//! of `docs/combat/regles.md`, then what the reference does not have: groups on several cells.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::tests::{mean, near, read, stats};
use super::*;
use crate::grid::GridCell;

fn cell(value: &Value) -> GridCell {
    let [q, r] = read(value);
    GridCell { q, r }
}

fn group(row: &Value) -> Group {
    let quality = read(&row["quality"]);
    let body = Fighter::person(&Person {
        side: read(&row["side"]),
        stats: stats(read(&row["stats"])),
        level: read(&row["level"]),
        ranged_level: read(&row["ranged"]),
        weapon: COMBAT.weapon(row["weapon"].as_str().unwrap()).unwrap(),
        quality,
        armor: COMBAT.armor(row["armor"].as_str().unwrap()).unwrap(),
        shield: read(&row["shield"]),
        posture: Posture::Aggressive,
        habit: None,
    });
    let officer = Officer { presence: read(&row["presence"]), command: read(&row["command"]) };
    let officer = Some(officer).filter(|_| read(&row["officer"]));
    let mut group = Group::new(body.side, read(&row["kind"]), body, read(&row["count"]), cell(&row["at"]), officer);
    group.joined(read(&row["lord"]));
    group.wall = read(&row["wall"]);
    group
}

#[test]
fn battles_are_those_of_the_reference_line_by_line() {
    let file: Vec<Value> = serde_json::from_str(include_str!("../../tests/data/groups.json")).unwrap();
    for row in &file {
        let seed = row["seed"].as_i64().unwrap();
        let ground = row["ground"].as_array().unwrap();
        let ground = ground.iter().map(|one| (cell(&one[0]), read(&one[1]))).collect();
        let groups: Vec<Group> = row["groups"].as_array().unwrap().iter().map(group).collect();
        let postures: [Posture; 2] = read(&row["postures"]);
        let mut battle = Battle::on_one_cell(groups, ground, seed);
        let mut commands = row["commands"].as_array().unwrap().iter();
        let mut reactions = row["reactions"].as_array().unwrap().iter();
        loop {
            match battle.step() {
                BattleStep::Over => break,
                BattleStep::TurnOver => {
                    // Saved and read again between two turns, it is the same.
                    battle = serde_json::from_str(&serde_json::to_string(&battle).unwrap()).unwrap();
                    let turn = commands.next().unwrap();
                    let orders = (0..battle.groups.len()).map(|i| {
                        let usual = &turn[0][i.to_string()];
                        if !usual.is_null() {
                            let posture = postures[usize::from(battle.groups[i].side)];
                            assert_eq!(json!(battle.habit(i, posture)), *usual, "battle {seed}, turn {}", battle.turn);
                        }
                        match &turn[1][i.to_string()] {
                            Value::Null => (GroupOrder::Hold, None),
                            order => read(order),
                        }
                    });
                    let orders: Vec<Command> = orders.collect();
                    battle.plan(&orders);
                }
                BattleStep::React { .. } => {
                    let [usual, reaction]: [Reaction; 2] = read(reactions.next().unwrap());
                    assert_eq!(battle.usual(), Some(usual), "battle {seed}, turn {}", battle.turn);
                    battle.react(reaction);
                }
            }
        }
        assert!(commands.next().is_none() && reactions.next().is_none(), "battle {seed} is shorter");
        let wanted = row["log"].as_array().unwrap();
        for (i, (event, wanted)) in battle.log.iter().zip(wanted).enumerate() {
            let line = json!([event.turn, event.what.key(), event.by, event.on, event.what.lost()]);
            assert_eq!(line, *wanted, "battle {seed}, line {i}");
        }
        assert_eq!(battle.log.len(), wanted.len(), "battle {seed}");
        assert_eq!(battle.dice().drawn, row["drawn"], "battle {seed}");
        for (i, (one, end)) in battle.groups.iter().zip(row["end"].as_array().unwrap()).enumerate() {
            let heart = one.heart();
            let found = json!([one.count, [heart.q, heart.r], one.routs, one.gone, one.officer.is_some(), one.lord]);
            assert_eq!(found, json!([end[0], end[3], end[4], end[5], end[6], end[7]]), "battle {seed}, group {i}");
            for (found, wanted) in [(one.life, &end[1]), (one.morale, &end[2])] {
                assert!((found - wanted.as_f64().unwrap()).abs() < 1e-6, "battle {seed}, group {i}: {found}, {wanted}");
            }
        }
        for side in 0..2 {
            let missing = |one: &Group| if usize::from(one.side) == side { one.first - one.count } else { 0 };
            let toll = toll(battle.groups.iter().map(missing).sum());
            assert_eq!(json!(toll), json!(row["tolls"][side].as_array().unwrap()[1..]), "battle {seed}");
        }
    }
}

fn plain(kind: GroupKind, side: u8, count: u32, level: f64, at: [i32; 2], officer: bool) -> Group {
    let archers = kind == GroupKind::Archers;
    let weapon = match kind {
        GroupKind::Archers => "woodenBow",
        GroupKind::Spears => "spear",
        _ => "ironSword",
    };
    let body = Fighter::person(&Person {
        side,
        stats: crate::people::Stats::all(11),
        level,
        ranged_level: level,
        weapon: COMBAT.weapon(weapon).unwrap(),
        quality: 50.0,
        armor: COMBAT.armor(if archers { "none" } else { "leather" }).unwrap(),
        shield: !archers && kind != GroupKind::Spears,
        posture: Posture::Aggressive,
        habit: None,
    });
    let officer = officer.then_some(Officer { presence: 11.0, command: 6.0 });
    Group::new(side, kind, body, count, GridCell { q: at[0], r: at[1] }, officer)
}

/// Plays it with the habits of each side, and gives the side that holds alone at the end.
fn play(mut battle: Battle, postures: [Posture; 2]) -> (Battle, Option<u8>) {
    loop {
        match battle.step() {
            BattleStep::Over => break,
            BattleStep::TurnOver => {
                let posture = |i: usize| postures[usize::from(battle.groups[i].side)];
                let orders: Vec<Command> = (0..battle.groups.len()).map(|i| battle.habit(i, posture(i))).collect();
                battle.plan(&orders);
            }
            BattleStep::React { .. } => battle.react(battle.usual().unwrap()),
        }
    }
    let won = match (battle.holds(0), battle.holds(1)) {
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    };
    (battle, won)
}

type Setup = (Vec<Group>, HashMap<GridCell, String>);

/// How many battles in a hundred each side wins.
fn shares(setup: &(impl Fn() -> Setup + Sync), one_cell: bool, postures: [Posture; 2]) -> [f64; 2] {
    [0, 1].map(|side| {
        100.0 * mean(600, |seed| {
            let (groups, ground) = setup();
            let battle =
                if one_cell { Battle::on_one_cell(groups, ground, seed) } else { Battle::new(groups, ground, seed) };
            f64::from(u8::from(play(battle, postures).1 == Some(side)))
        })
    })
}

const CHARGE: [Posture; 2] = [Posture::Aggressive, Posture::Aggressive];
const DEFEND: [Posture; 2] = [Posture::Defensive, Posture::Aggressive];

fn face_to_face(one: u32, other: u32, officer: bool, wall: usize) -> impl Fn() -> Setup + Sync {
    move || {
        let mut ours = plain(GroupKind::Infantry, 0, one, 6.0, [0, 0], officer);
        ours.wall = wall;
        (vec![ours, plain(GroupKind::Infantry, 1, other, 6.0, [0, 3], true)], HashMap::new())
    }
}

/// 24 on foot, 16 archers, 20 spears and 8 scouts in the woods against 72 raiders: the first screen.
fn town() -> Setup {
    let at = |x: i32, y: i32| [x, (y - x) / 2];
    let (foot, bows) = (GroupKind::Infantry, GroupKind::Archers);
    let groups = vec![
        plain(foot, 0, 24, 6.0, at(2, 0), true),
        plain(bows, 0, 16, 6.0, at(1, 1), true),
        plain(GroupKind::Spears, 0, 20, 6.0, at(1, 3), true),
        plain(bows, 0, 8, 6.0, at(3, -1), true),
        plain(foot, 1, 34, 6.0, at(7, 1), true),
        plain(bows, 1, 14, 6.0, at(8, 0), true),
        plain(foot, 1, 24, 6.0, at(7, 3), true),
    ];
    let ground = [(0, 0, "houses"), (0, 2, "forge"), (1, 1, "houses"), (-1, 1, "cult"), (3, -3, "forest")];
    let ground = ground.into_iter().chain([(3, -1, "forest"), (4, -2, "forest"), (4, -4, "forest")]);
    let cell = |[q, r]: [i32; 2]| GridCell { q, r };
    (groups, ground.map(|(x, y, slug)| (cell(at(x, y)), slug.into())).collect())
}

#[test]
fn battles_give_the_tables_of_the_rules_on_one_cell_or_several() {
    for one_cell in [true, false] {
        let shares = |one, other, officer, wall, postures| {
            shares(&face_to_face(one, other, officer, wall), one_cell, postures)
        };
        near("thirty against thirty", shares(30, 30, true, 0, CHARGE)[0], 45.0, 4.0);
        near("without an officer", shares(30, 30, false, 0, CHARGE)[0], 15.0, 4.0);
        near("the place lost without a wall", shares(30, 40, true, 0, DEFEND)[1], 29.0, 4.0);
        near("the place lost behind a wall", shares(30, 40, true, 3, DEFEND)[1], 2.0, 2.0);
        near("five behind a wall", shares(5, 40, true, 3, DEFEND)[1], 100.0, 1.0);
        // Measured with the reference.
        near("the town alone", self::shares(&town, one_cell, DEFEND)[1], 5.0, 3.0);
    }
}

#[test]
fn a_big_group_takes_up_to_three_cells_in_line() {
    let (groups, ground) = town();
    let battle = Battle::new(groups, ground, 1);
    let cells: Vec<usize> = battle.groups.iter().map(|group| group.cells.len()).collect();
    assert_eq!(cells, [3, 2, 3, 1, 3, 2, 3]);

    let foot = |side, r| plain(GroupKind::Infantry, side, 24, 6.0, [0, r], true);
    let battle = Battle::new(vec![foot(0, 0), foot(1, 4)], HashMap::new(), 1);
    let enemy = battle.groups[1].heart().to_hex();
    assert!(battle.groups[0].cells.iter().all(|cell| cell.to_hex().unsigned_distance_to(enemy) == 4));
}

#[test]
fn groups_never_share_a_cell_nor_stand_in_water() {
    let file: Vec<Value> = serde_json::from_str(include_str!("../../tests/data/groups.json")).unwrap();
    for row in &file {
        let ground = row["ground"].as_array().unwrap();
        let ground = ground.iter().map(|one| (cell(&one[0]), read(&one[1]))).collect();
        let groups: Vec<Group> = row["groups"].as_array().unwrap().iter().map(group).collect();
        let mut battle = Battle::new(groups, ground, 1);
        loop {
            let mut all: Vec<GridCell> = Vec::new();
            for group in battle.groups.iter().filter(|group| group.is_active()) {
                assert!(group.cells.iter().all(|cell| group.heart().to_hex().unsigned_distance_to(cell.to_hex()) <= 1));
                all.extend(&group.cells);
            }
            assert!(all.iter().all(|cell| !battle.cover(*cell).blocked), "{}", row["seed"]);
            let count = all.len();
            all.sort_by_key(|cell| (cell.q, cell.r));
            all.dedup();
            assert_eq!(count, all.len(), "battle {}, turn {}", row["seed"], battle.turn);
            match battle.step() {
                BattleStep::Over => break,
                BattleStep::React { .. } => battle.react(battle.usual().unwrap()),
                BattleStep::TurnOver => {
                    let count = battle.groups.len();
                    let orders: Vec<Command> = (0..count).map(|i| battle.habit(i, Posture::Aggressive)).collect();
                    battle.plan(&orders);
                }
            }
        }
    }
}

#[test]
fn the_likely_order_is_the_one_played_without_chance() {
    let (groups, ground) = town();
    let battle = Battle::new(groups, ground, 1);
    let order = battle.likely_order(&[GroupOrder::Hold; 7]);
    assert!(order.is_sorted_by(|a, b| a.1 >= b.1) && order.len() == 7);
    // To step back is quicker than to hold, by three points.
    let mut orders = [GroupOrder::Hold; 7];
    orders[2] = GroupOrder::Withdraw;
    let of = |order: &[(usize, f64)]| order.iter().find(|(i, _)| *i == 2).unwrap().1;
    assert!((of(&battle.likely_order(&orders)) - of(&order) - 3.0).abs() < 1e-9);
}

#[test]
fn every_line_of_a_battle_has_its_sentence() {
    let order = GroupOrder::Charge;
    let hit = |(reaction, success)| GroupWhat::Hit { order, reaction, success, lost: 1 };
    let hits = Reaction::ALL.into_iter().flat_map(|reaction| [(reaction, true), (reaction, false)]).map(hit);
    let others = [
        GroupWhat::Return { lost: 0 },
        GroupWhat::Ambush { lost: 0 },
        GroupWhat::Move { order },
        GroupWhat::Officer,
        GroupWhat::Commander,
        GroupWhat::Rout,
        GroupWhat::Rally,
    ];
    assert!(hits.chain(others).all(|what| what.sentence().is_some()));
}

#[test]
fn a_lord_beside_a_group_gives_it_courage_and_takes_risks() {
    let mut groups = town().0;
    let before = groups[0].morale;
    groups[0].joined(true);
    groups[0].joined(true);
    assert_eq!(groups[0].morale, before + 10.0);
    let wounded = mean(600, |seed| {
        let (battle, _) = play(Battle::new(groups.clone(), town().1, seed), DEFEND);
        f64::from(u8::from(!battle.groups[0].lord))
    });
    assert!((0.1..0.6).contains(&wounded), "{wounded}");
    // The risk that the screen tells is this one.
    let battle = Battle::new(town().0, town().1, 1);
    let posture = |i: usize| DEFEND[usize::from(battle.groups[i].side)];
    let postures: Vec<Posture> = (0..7).map(posture).collect();
    let orders: Vec<Command> = (0..7).map(|i| battle.habit(i, postures[i])).collect();
    let risk = battle.risk(0, &orders, &postures);
    assert!((risk - wounded).abs() < 0.12, "{risk}, {wounded}");
}
