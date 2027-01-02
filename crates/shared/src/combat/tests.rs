//! The engine against the fights of the reference, see `tests/data/combat.py`, then against the
//! tables of `docs/combat/regles.md`.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::*;
use crate::people::Stats;

pub(super) fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

pub(super) fn stats([vigor, dexterity, perception, mind, will, presence]: [i32; 6]) -> Stats {
    Stats { vigor, dexterity, perception, mind, will, presence }
}

fn ordinary() -> Person<'static> {
    Person {
        side: 0,
        stats: Stats::all(11),
        level: 5.0,
        ranged_level: 5.0,
        weapon: COMBAT.weapon("ironSword").unwrap(),
        quality: 50.0,
        armor: COMBAT.armor("none").unwrap(),
        shield: false,
        posture: Posture::Aggressive,
        habit: None,
    }
}

fn fighter(row: &Value) -> Fighter {
    let side = read(&row["side"]);
    let quality = read(&row["quality"]);
    if let Some(foe) = row["foe"].as_str() {
        return Fighter::foe(COMBAT.foe(foe).unwrap(), side, quality);
    }
    Fighter::person(&Person {
        side,
        stats: stats(read(&row["stats"])),
        level: read(&row["level"]),
        ranged_level: read(&row["ranged"]),
        weapon: COMBAT.weapon(row["weapon"].as_str().unwrap()).unwrap(),
        quality,
        armor: COMBAT.armor(row["armor"].as_str().unwrap()).unwrap(),
        shield: read(&row["shield"]),
        posture: read(&row["posture"]),
        habit: read(&row["habit"]),
    })
}

fn line(event: &Event) -> Value {
    let mut line = vec![json!(event.turn), json!(event.what.key()), json!(event.by), json!(event.on)];
    if let What::Strike(strike) = &event.what {
        line.extend([json!(strike.action), json!(strike.lost), json!(strike.returned), json!(strike.life)]);
    }
    line.into()
}

/// Plays until `limit` turns. `order` and `react` choose for everyone.
fn play(
    fight: &mut Fight,
    limit: u32,
    mut order: impl FnMut(&mut Fight, usize) -> Order,
    mut react: impl FnMut(&Fight, usize, usize, Action, &[Reaction]) -> Option<Reaction>,
) {
    loop {
        match fight.step() {
            Step::Over => return,
            Step::TurnOver if fight.is_continuous() => {}
            Step::TurnOver if fight.turn >= limit => return,
            Step::TurnOver => {
                let still = Order { action: Action::Guard, target: None };
                let orders: Vec<Order> = (0..fight.fighters.len())
                    .map(|i| if fight.fighters[i].stands() { order(fight, i) } else { still })
                    .collect();
                fight.plan(&orders);
            }
            Step::Act { at, .. } if at > f64::from(limit) * COMBAT.settings.continuous_turn_s => return,
            Step::Act { by, .. } => {
                let order = order(fight, by);
                fight.order(order);
            }
            Step::React { by, on, action, choices } => {
                let reaction = react(fight, by, on, action, &choices);
                fight.react(reaction);
            }
        }
    }
}

fn usual(fight: &Fight, _: usize, on: usize, _: Action, choices: &[Reaction]) -> Option<Reaction> {
    fight.fighters[on].usual(choices)
}

#[test]
fn fights_are_those_of_the_reference_line_by_line() {
    let file: Vec<Value> = serde_json::from_str(include_str!("../../tests/data/combat.json")).unwrap();
    for row in &file {
        let name = format!("fight {}", row["seed"]);
        let fighters = row["fighters"].as_array().unwrap().iter().map(fighter).collect();
        let mut fight = Fight::new(fighters, read(&row["seed"]), read(&row["gap"]));
        if read(&row["continuous"]) {
            fight.run_on();
        }
        let chosen: bool = read(&row["chosen"]);
        let mut orders = row["orders"].as_array().unwrap().iter();
        let mut reactions = row["reactions"].as_array().unwrap().iter();
        play(
            &mut fight,
            25,
            |fight, i| {
                let (who, action, target): (usize, _, _) = read(orders.next().unwrap());
                let habit = fight.habit(i);
                let order = Order { action, target };
                assert_eq!(who, i, "{name}");
                assert!(chosen || habit == order, "{name}: {habit:?} instead of {order:?}");
                // Saved and read again at each choice: it changes nothing.
                let saved = serde_json::to_string(fight).unwrap();
                *fight = serde_json::from_str(&saved).unwrap();
                order
            },
            |fight, _, on, _, choices| {
                let (who, wanted, reaction): (usize, Vec<Reaction>, _) = read(reactions.next().unwrap());
                assert_eq!((who, &wanted[..]), (on, choices), "{name}");
                assert!(chosen || fight.fighters[on].usual(choices) == reaction, "{name}");
                reaction
            },
        );
        assert!(orders.next().is_none() && reactions.next().is_none(), "{name} is too short");
        for (found, wanted) in fight.log.iter().zip(row["log"].as_array().unwrap()) {
            assert_eq!(&line(found), wanted, "{name}");
        }
        assert_eq!(fight.log.len(), row["log"].as_array().unwrap().len(), "{name}");

        for (one, wanted) in fight.fighters.iter().zip(row["end"].as_array().unwrap()) {
            let Wear { weapon, shield, armor } = one.wear;
            let found = json!([one.life, one.breath, one.habit, weapon, shield, armor, one.fled, one.yielded]);
            assert_eq!(&found, wanted, "{name}");
        }
        for (one, wanted) in fight.fighters.iter().zip(row["after"].as_array().unwrap()) {
            let (healer, spared, slug, days): (bool, bool, String, u32) = read(wanted);
            let found = match aftermath(one, healer, spared, &mut fight.dice) {
                Aftermath::Dead => (json!("dead"), 0),
                Aftermath::Wounded(severity, days) => (json!(severity), days),
            };
            assert_eq!(found, (json!(slug), days), "{name}");
        }
        assert_eq!(fight.dice.drawn, read::<i64>(&row["drawn"]), "{name}");
    }
}

#[test]
fn every_line_has_its_sentence() {
    let strike = |reaction, success| {
        What::Strike(Strike { action: Action::Strike, reaction, success, odds: 0.0, lost: 0, returned: 0, life: 0 })
    };
    let mut lines = vec![
        strike(None, true),
        What::Miss,
        What::Approach,
        What::Guard,
        What::Flee { success: true },
        What::Flee { success: false },
        What::Yield,
        What::Down,
        What::Cancelled,
        strike(Some(Reaction::Brace), true),
    ];
    for reaction in [Reaction::Dodge, Reaction::Parry, Reaction::Counter] {
        lines.extend([strike(Some(reaction), true), strike(Some(reaction), false)]);
    }
    for what in lines {
        assert!((0..5).all(|rank| what.sentence(rank).is_some()), "{}", what.key());
    }
}

#[test]
fn a_fight_changes_its_pace_without_losing_anything() {
    let person = ordinary();
    let pair = vec![Fighter::person(&person), Fighter::person(&Person { side: 1, ..person })];
    for seed in 1..200 {
        let mut fight = Fight::new(pair.clone(), seed, 0);
        // Two turns, two in continuous, then turns again.
        play(&mut fight, 2, Fight::habit, usual);
        let (before, log) = (fight.fighters.clone(), fight.log.len());
        fight.run_on();
        assert_eq!((&before, log), (&fight.fighters, fight.log.len()));
        let mut acted = [0, 0];
        while !fight.is_over() && fight.turn < 5 {
            match fight.step() {
                Step::Act { by, .. } => {
                    acted[by] += 1;
                    let order = fight.habit(by);
                    fight.order(order);
                }
                Step::React { on, choices, .. } => fight.react(fight.fighters[on].usual(&choices)),
                _ => {}
            }
        }
        if !fight.is_over() {
            assert_eq!(fight.turn, 5);
            assert!(acted.iter().all(|times| (1..=3).contains(times)), "fight {seed}: {acted:?}");
        }
        let orders = [0, 1].map(|i| fight.habit(i));
        fight.plan(&orders);
        play(&mut fight, 60, Fight::habit, usual);
        assert!(fight.is_over());
        assert!(fight.log.windows(2).all(|two| two[0].turn <= two[1].turn));
    }
}

#[test]
fn the_chance_shown_is_the_one_played() {
    let person = ordinary();
    let pair = vec![Fighter::person(&person), Fighter::person(&Person { side: 1, ..person })];
    let mut fight = Fight::new(pair, 3, 0);
    play(&mut fight, 60, Fight::habit, |fight, _, _, _, choices| {
        for reaction in choices {
            let shown = fight.odds_now(*reaction).unwrap();
            let mut next = fight.clone();
            next.react(Some(*reaction));
            let strike = next.log.iter().rev().find_map(|event| match &event.what {
                What::Strike(strike) => Some(strike),
                _ => None,
            });
            assert_eq!(strike.unwrap().odds, shown);
        }
        fight.fighters[0].usual(choices)
    });
}

#[test]
fn a_protector_strikes_the_one_who_hurts_their_companion() {
    let person = ordinary();
    let wolf = || Fighter::foe(COMBAT.foe("wolf").unwrap(), 1, 50.0);
    let mut guard = Fighter::person(&Person { posture: Posture::Protector, ..person.clone() });
    guard.protects = Some(1);
    let mut fight = Fight::new(vec![guard, Fighter::person(&person), wolf(), wolf()], 1, 0);
    // The second wolf is the weakest, but the first one bites.
    fight.fighters[3].life = 20;
    assert_eq!(fight.prey(0), Some(3));
    let strike = Strike {
        action: Action::Strike, reaction: None, success: true, odds: 0.0, lost: 5, returned: 0, life: 9,
    };
    fight.log.push(Event { turn: 1, by: Some(2), on: Some(1), what: What::Strike(strike) });
    assert_eq!(fight.prey(0), Some(2));
    fight.fighters[2].life = 0;
    assert_eq!(fight.prey(0), Some(3));
}

#[test]
fn a_fight_is_dangerous_when_outnumbered_or_before_a_bear() {
    let against = |people: usize, foes: &[&str]| {
        let foes = foes.iter().map(|foe| Fighter::foe(COMBAT.foe(foe).unwrap(), 1, 50.0));
        let fighters = (0..people).map(|_| Fighter::person(&ordinary())).chain(foes).collect();
        Fight::new(fighters, 1, 0).is_dangerous(0)
    };
    assert!(!against(1, &["wolf"]) && !against(2, &["wolf"; 2]) && !against(1, &["boar"]));
    assert!(against(1, &["wolf"; 2]) && against(3, &["bear"]));
}

#[test]
fn each_piece_of_leather_is_worth_half_a_point() {
    let pieces = |worn: &[i32]| COMBAT.armor_of(worn).armor;
    assert_eq!([pieces(&[]), pieces(&[21]), pieces(&[40]), pieces(&[40, 41, 42, 43])], [0.0, 0.0, 0.5, 2.0]);
}

// ─── The tables of the rules ────────────────────────────────────────

const DUELS: i64 = 10_000;

/// Plays fights on several threads and gives the mean of what `count` finds in each.
pub(super) fn mean(fights: i64, count: impl Fn(i64) -> f64 + Sync) -> f64 {
    let (threads, count) = (4, &count);
    let sums = std::thread::scope(|scope| {
        let run = |first| move || (first..=fights).step_by(threads as usize).map(count).sum::<f64>();
        let all: Vec<_> = (1..=threads).map(|first| scope.spawn(run(first))).collect();
        all.into_iter().map(|one| one.join().unwrap()).sum::<f64>()
    });
    sums / fights as f64
}

fn duel(a: &Person, b: &Person, seed: i64, continuous: bool) -> Fight {
    let pair = vec![Fighter::person(a), Fighter::person(&Person { side: 1, ..b.clone() })];
    let mut fight = Fight::new(pair, seed, 0);
    if continuous {
        fight.run_on();
    }
    play(&mut fight, 60, Fight::habit, usual);
    fight
}

/// How many duels in a hundred the first one wins.
fn wins(a: &Person, b: &Person, continuous: bool) -> f64 {
    100.0 * mean(DUELS, |seed| f64::from(duel(a, b, seed, continuous).fighters[0].stands()))
}

pub(super) fn near(what: &str, found: f64, wanted: f64, by: f64) {
    println!("{what}: {found:.1}, rules {wanted}");
    assert!((found - wanted).abs() <= by, "{what}: {found:.1} instead of {wanted}");
}

fn quick() -> Person<'static> {
    Person { stats: stats([9, 16, 12, 11, 10, 8]), ..ordinary() }
}

fn heavy() -> Person<'static> {
    Person { stats: stats([16, 8, 10, 9, 15, 8]), ..ordinary() }
}

#[test]
fn ten_thousand_duels_give_the_tables_of_the_rules() {
    let person = ordinary();
    let habit = |one: &Person<'static>, habit| Person { habit: Some(habit), ..one.clone() };
    // The rules say that the heavy one wears mail; the reference measures them without.
    for (name, one, wanted) in [
        ("ordinary", &person, [31.0, 49.0, 39.0]),
        ("quick", &quick(), [63.0, 49.0, 32.0]),
        ("heavy", &heavy(), [36.0, 90.0, 98.0]),
    ] {
        for (reaction, wanted) in [Reaction::Dodge, Reaction::Parry, Reaction::Brace].into_iter().zip(wanted) {
            near(&format!("{name}, {reaction:?}"), wins(&habit(one, reaction), &person, false), wanted, 2.5);
        }
    }
    let usual = [&person, &quick(), &heavy()].map(|one| Fighter::person(one).habit);
    assert_eq!(usual, [Reaction::Parry, Reaction::Dodge, Reaction::Brace]);

    let level = |level| Person { level, ..ordinary() };
    for (name, a, b, wanted) in [
        ("as good", person.clone(), &person, 50.0),
        ("three levels more", level(8.0), &person, 76.0),
        ("five levels more", level(10.0), &person, 88.0),
        ("quick against heavy", quick(), &heavy(), 47.5),
    ] {
        let (turns, continuous) = (wins(&a, b, false), wins(&a, b, true));
        near(name, turns, wanted, 2.0);
        near(&format!("{name}, in continuous"), continuous, turns, 2.0);
    }
}

/// A player who looks at the blow announced, at their breath and at their state.
fn careful_reaction(fight: &Fight, by: usize, on: usize, action: Action, choices: &[Reaction]) -> Option<Reaction> {
    let target = &fight.fighters[on];
    let blow = power(&fight.fighters[by], action, false);
    let cost = |reaction: &Reaction| {
        let breath = f64::from(reaction.rule().breath) * if target.breath < 35 { 0.35 } else { 0.12 };
        let moves = matches!(reaction, Reaction::Dodge | Reaction::Counter) && action != Action::Feint;
        let odds = fight.odds_now(*reaction).unwrap();
        expected(blow, odds, target, *reaction) + breath + if moves { 1.5 } else { 0.0 }
    };
    choices.iter().copied().min_by(|a, b| cost(a).total_cmp(&cost(b)))
}

fn careful_order(fight: &Fight, i: usize) -> Order {
    let target = fight.prey(i);
    let (one, other) = (&fight.fighters[i], &fight.fighters[target.unwrap()]);
    let allowed = one.allowed();
    let open = other.is(State::Exposed) || other.breath < 8;
    let dodges = other.habit == Reaction::Dodge;
    let action = match () {
        _ if allowed.contains(&Action::LastStand) => Action::LastStand,
        _ if one.breath < 20 => Action::Guard,
        _ if allowed.contains(&Action::Heavy) && (open || !dodges) => Action::Heavy,
        _ if allowed.contains(&Action::Feint) && allowed.contains(&Action::Heavy) => Action::Feint,
        _ => Action::Strike,
    };
    Order { action, target }
}

#[test]
fn choosing_is_worth_it() {
    let pair = [0, 1].map(|side| Fighter::person(&Person { side, ..ordinary() }));
    let won = mean(DUELS, |seed| {
        let mut fight = Fight::new(pair.to_vec(), seed, 0);
        let order = |fight: &mut Fight, i| if i == 0 { careful_order(fight, i) } else { fight.habit(i) };
        play(&mut fight, 60, order, |fight, by, on, action, choices| {
            if on == 0 { careful_reaction(fight, by, on, action, choices) } else { usual(fight, by, on, action, choices) }
        });
        f64::from(fight.fighters[0].stands())
    });
    near("who chooses, against who does not", 100.0 * won, 68.0, 2.0);
}

#[test]
fn the_first_blow_does_not_decide_a_duel() {
    let person = ordinary();
    // The one who wins struck first; the one who wins had lost more life after three turns.
    let tell = |seed| {
        let fight = duel(&person, &person, seed, false);
        let winner = fight.fighters.iter().position(Fighter::stands)?;
        let strikes = || {
            fight.log.iter().filter_map(|event| match &event.what {
                What::Strike(strike) => Some((event.turn, event.by?, event.on?, strike)),
                _ => None,
            })
        };
        let first = strikes().find(|(_, _, _, strike)| strike.lost >= 10).map(|(_, by, ..)| by == winner);
        let mut lost = [0, 0];
        for (_, by, on, strike) in strikes().filter(|(turn, ..)| *turn <= 3) {
            lost[on] += strike.lost;
            lost[by] += strike.returned;
        }
        let comes_back = (lost[0] != lost[1] && fight.turn > 3).then_some(lost[winner] > lost[1 - winner]);
        Some((first, comes_back))
    };
    let all: Vec<_> = (1..=DUELS).filter_map(tell).collect();
    let part = |answers: Vec<bool>| {
        100.0 * answers.iter().filter(|yes| **yes).count() as f64 / answers.len() as f64
    };
    near("struck first, then won", part(all.iter().filter_map(|one| one.0).collect()), 57.0, 2.0);
    near("behind after three turns, then won", part(all.iter().filter_map(|one| one.1).collect()), 29.0, 2.0);
}

#[test]
fn beasts_and_bandits_are_as_dangerous_as_in_the_rules() {
    let person = ordinary();
    let weapon = |slug| COMBAT.weapon(slug).unwrap();
    let armor = |slug| COMBAT.armor(slug).unwrap();
    let hunter = Person { level: 8.0, ranged_level: 8.0, weapon: weapon("spear"), armor: armor("leather"), ..ordinary() };
    let knight = Person {
        stats: stats([15, 14, 12, 11, 13, 12]),
        level: 16.0,
        armor: armor("plate"),
        shield: true,
        ..ordinary()
    };
    // How many are won in a hundred, how many people fall in one.
    for (name, one, people, foes, won, down) in [
        ("a wolf", &person, 1, &["wolf"][..], 100.0, 0.0),
        ("two wolves", &person, 1, &["wolf"; 2], 87.0, 0.13),
        ("four wolves", &person, 1, &["wolf"; 4], 2.0, 0.98),
        ("a boar", &person, 1, &["boar"], 100.0, 0.0),
        ("a bear", &person, 1, &["bear"], 0.0, 1.0),
        ("three hunters, a bear", &hunter, 3, &["bear"], 100.0, 0.01),
        ("three hunters, six wolves", &hunter, 3, &["wolf"; 6], 100.0, 0.65),
        ("a bandit", &person, 1, &["bandit"], 64.0, 0.35),
        ("three hunters, a chief and two bandits", &hunter, 3, &["banditChief", "bandit", "bandit"], 23.0, 2.68),
        ("a knight, a wolf", &knight, 1, &["wolf"], 100.0, 0.0),
    ] {
        let play_one = |seed| {
            let foes = foes.iter().map(|foe| Fighter::foe(COMBAT.foe(foe).unwrap(), 1, 50.0));
            let fighters = (0..people).map(|_| Fighter::person(one)).chain(foes).collect();
            let mut fight = Fight::new(fighters, seed, 0);
            play(&mut fight, 60, Fight::habit, usual);
            fight.fighters.truncate(people);
            fight.fighters
        };
        near(name, 100.0 * mean(3000, |seed| f64::from(play_one(seed).iter().any(Fighter::stands))), won, 3.0);
        let fallen = |seed| play_one(seed).iter().filter(|one| one.life <= 0).count() as f64;
        near(&format!("{name}, fallen"), mean(3000, fallen), down, 0.08);
        if name == "a knight, a wolf" {
            let hurt = |seed| f64::from(play_one(seed).iter().any(|one| one.life < one.max_life));
            near("a knight hurt by a wolf", 100.0 * mean(3000, hurt), 10.0, 3.0);
        }
    }
}

#[test]
fn one_in_three_dies_of_a_fall_without_a_healer() {
    let mut one = Fighter::person(&ordinary());
    one.life = 0;
    let mut dice = Dice::new(3);
    for (healer, wanted) in [(false, 35.0), (true, 18.0)] {
        let dead = (0..DUELS).filter(|_| aftermath(&one, healer, false, &mut dice) == Aftermath::Dead).count();
        near("dead", 100.0 * dead as f64 / DUELS as f64, wanted, 1.5);
    }
    assert_eq!(aftermath(&one, false, true, &mut dice), Aftermath::Wounded(Severity::Severe, 30));
}

#[test]
fn a_duel_stops_at_a_fifth_of_the_life_and_never_kills() {
    let mut strong = Person { stats: stats([18, 14, 11, 11, 11, 11]), level: 15.0, ..ordinary() };
    strong.weapon = COMBAT.weapon("warAxe").unwrap();
    let (mut ends, mut turns) = ([0; 3], 0);
    for seed in 1..=2000 {
        let mut fight = Fight::duel([Fighter::person(&strong), Fighter::person(&ordinary())], seed);
        play(&mut fight, 60, Fight::habit, usual);
        turns += fight.turn;
        for one in &fight.fighters {
            assert!(f64::from(one.life) >= 0.2 * f64::from(one.max_life), "{one:?}");
            let Aftermath::Wounded(severity, days) = after_duel(one, false) else { panic!("dead") };
            assert!(severity <= Severity::Light && days <= 3);
        }
        let standing: Vec<bool> = fight.fighters.iter().map(Fighter::stands).collect();
        let end = match standing[..] {
            [true, false] => 0,
            [false, true] => 1,
            _ => 2,
        };
        ends[end] += 1;
        if fight.fighters[1].is_down() {
            assert!(matches!(fight.log.last(), Some(Event { on: Some(1), what: What::Down, .. })));
        }
    }
    println!("{ends:?}, {} turns", f64::from(turns) / 2000.0);
    assert!(ends[0] > 1500 && ends[2] == 0, "{ends:?}");

    let hurt = Fighter { life: 90, max_life: 100, ..Fighter::person(&ordinary()) };
    assert_eq!(after_duel(&hurt, false), Aftermath::Wounded(Severity::None, 0));
}

#[test]
fn equals_win_as_many_duels() {
    let wins = |seed| {
        let mut fight = Fight::duel([Fighter::person(&ordinary()), Fighter::person(&ordinary())], seed);
        play(&mut fight, 60, Fight::habit, usual);
        f64::from(fight.fighters[0].stands())
    };
    near("equals in a duel of honour", 100.0 * mean(DUELS, wins), 50.0, 2.0);
}
