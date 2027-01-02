//! The rules against the results of the reference: see `tests/data/people.py`.

use std::collections::HashMap;

use serde_json::Value;

use super::*;
use crate::goods::Making;

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn expected() -> Value {
    json(include_str!("../../tests/data/people.json"))
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().unwrap().iter()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// The catalogue as the seed fills the database.
fn catalogue() -> Catalogue {
    let people = json(include_str!("../../../../tools/game_seed/data/people.json"));
    let lookups = json(include_str!("../../../../tools/game_seed/data/lookups.json"));
    let ids = |keys: &[&str], source: &Value| -> HashMap<String, i16> {
        keys.iter()
            .flat_map(|key| list(source, key))
            .map(|row| (text(&row["slug"]).into(), row["id"].as_i64().unwrap() as i16))
            .collect()
    };
    let skills = ids(&["basic_skills", "skills"], &people);
    let families = ids(&["skill_families"], &people);
    let professions = ids(&["professions"], &lookups);
    let find = |map: &HashMap<String, i16>, value: &Value| value.as_str().map(|slug| map[slug]);
    let mut catalogue = Catalogue::new(
        list(&people, "basic_skills").chain(list(&people, "skills")).map(|row| Skill {
            id: skills[text(&row["slug"])],
            slug: text(&row["slug"]).into(),
            family: find(&families, &row["family"]),
            stats: list(row, "stats").map(|slug| Stat::from_slug(text(slug)).unwrap()).collect(),
            base: find(&skills, &row["base"]),
        }),
        list(&people, "skill_links").map(|row| {
            let link = Link::from_slug(text(&row["strength"])).unwrap();
            (skills[text(&row["a"])], skills[text(&row["b"])], link)
        }),
        list(&people, "profession_skills").map(|row| {
            let trade = Trade {
                main: find(&skills, &row["main"]),
                second: find(&skills, &row["second"]),
            };
            (professions[text(&row["profession"])], trade)
        }),
    );
    let needs = list(&people, "needs").map(|row| NeedRule {
        id: row["id"].as_i64().unwrap() as i16,
        need: need(text(&row["slug"])),
        weight: number(&row["weight"]),
        expected_from: row["expected_from"].as_i64().unwrap() as i16,
    });
    catalogue.needs = needs.collect();
    let traits = list(&people, "traits").map(|row| TraitRule {
        id: row["id"].as_i64().unwrap() as i16,
        kind: Trait::from_slug(text(&row["slug"])).unwrap(),
        cure: row["cure"].as_str().map(need),
    });
    catalogue.traits = traits.collect();
    let goods = list(&people, "item_needs").map(|row| Good {
        item: item(text(&row["item"])),
        need: need(text(&row["need"])),
        parts: number(&row["amount"]),
        group: row["food_group"].as_str().unwrap_or_default().into(),
    });
    catalogue.goods = goods.collect();
    catalogue
}

fn need(slug: &str) -> Need {
    Need::from_slug(slug).unwrap()
}

fn item(slug: &str) -> i32 {
    let items = json(include_str!("../../../../tools/game_seed/data/items.json"));
    let row = list(&items, "items").find(|row| row["slug"] == slug).unwrap();
    row["id"].as_i64().unwrap() as i32
}

fn stats(value: &Value) -> Stats {
    serde_json::from_value(value.clone()).unwrap()
}

fn hours(catalogue: &Catalogue, value: &Value) -> Hours {
    let known = value.as_object().unwrap().iter();
    known.map(|(slug, h)| (catalogue.by_slug(slug).unwrap().id, number(h))).collect()
}

#[track_caller]
fn same(found: f64, expected: f64) {
    assert!((found - expected).abs() <= 1e-9 * expected.abs().max(1.0), "{found} != {expected}");
}

#[test]
fn birth_and_age_are_those_of_the_reference() {
    let catalogue = catalogue();
    assert_eq!((catalogue.skills.len(), catalogue.basics().count()), (33, 5));
    for case in list(&expected(), "stats") {
        let mut draws = list(case, "draws").map(number);
        let birth = Stats::at_birth(|| draws.next().unwrap());
        assert_eq!(birth, stats(&case["birth"]));
        let age = number(&case["age"]);
        assert_eq!(birth.at_age(age), stats(&case["now"]));
        same(global_level(age), number(&case["global_level"]));
        for (slug, top) in case["caps"].as_object().unwrap() {
            same(cap(catalogue.by_slug(slug).unwrap(), &birth), number(top));
        }
    }
}

#[test]
fn learning_is_that_of_the_reference() {
    let catalogue = catalogue();
    let jobs = json(include_str!("../../../../tools/game_seed/data/lookups.json"));
    for case in list(&expected(), "learning") {
        let birth = stats(&case["birth"]);
        let age = number(&case["age"]);
        let job = list(&jobs, "professions").find(|job| job["slug"] == case["job"]).unwrap();
        let learner = Learner {
            birth,
            now: birth.at_age(age),
            trade: catalogue.trade(job["id"].as_i64().unwrap() as i16),
            character: Character::default(),
        };
        let master = case["master"].as_array().map(|master| Master {
            presence: master[0].as_i64().unwrap() as i32,
            level: number(&master[1]),
            patient: false,
        });
        let skill = catalogue.by_slug(text(&case["skill"])).unwrap();
        let mut known = hours(&catalogue, &case["known"]);
        same(knowledge(&known, skill, &birth, age), number(&case["knowledge"]));
        learn(&catalogue, &mut known, skill, number(&case["spent"]), &learner, master);
        let after = hours(&catalogue, &case["after"]);
        assert_eq!(known.len(), after.len());
        for (id, hours) in after {
            same(known[&id], hours);
        }
    }
}

#[test]
fn forgetting_is_that_of_the_reference() {
    for case in list(&expected(), "forgetting") {
        let given: Vec<f64> = list(case, "case").map(number).collect();
        same(forget(given[0], given[1], given[2], given[3], 1.0), number(&case["left"]));
    }
}

#[test]
fn work_is_that_of_the_reference() {
    for case in list(&expected(), "working") {
        let (level, quality) = (number(&case["level"]), number(&case["quality"]));
        same(work_speed(level, Some(quality), &Condition::FINE), number(&case["speed"]));
        let making = Making { material: quality, ..Making::new(level, number(&case["threshold"])) };
        match making.quality(Character::default(), 0.5) {
            Some(made) => same(made, number(&case["made"])),
            None => assert!(case["made"].is_null()),
        }
    }
}

#[test]
fn a_recruit_can_do_the_simplest_work() {
    let catalogue = catalogue();
    let mut known = Hours::new();
    with_basics(&catalogue, &mut known);
    for skill in catalogue.skills.values().filter(|skill| skill.base.is_some()) {
        same(knowledge(&known, skill, &Stats::all(11), 18.0), 1.0);
    }
}

#[test]
fn happiness_is_that_of_the_reference() {
    let catalogue = catalogue();
    assert_eq!(catalogue.needs.len(), Need::ALL.len());
    for case in list(&expected(), "moods") {
        let mut satisfaction = Satisfaction::default();
        for (slug, value) in case["sat"].as_object().unwrap() {
            satisfaction.set(need(slug), number(value));
        }
        let (rank, settler) = (case["rank"].as_i64().unwrap() as i16, case["settler"] == true);
        let ration = number(&case["ration"]);
        let aimed = happiness_aimed(&catalogue.needs, &satisfaction, rank, settler, number(&case["bonus"]), ration);
        same(aimed, number(&case["aimed"]));
        let after = happiness_after(number(&case["happiness"]), aimed, number(&case["days"]));
        same(after, number(&case["after"]));
        let there = case["there"].as_i64().unwrap() as i32;
        same(leaving(number(&case["unhappy"]), there, 1.0), number(&case["leaves"]));
    }
    for case in list(&expected(), "tables") {
        let kinds = case["kinds"].as_i64().unwrap() as usize;
        same(table(number(&case["ration"]), kinds), number(&case["worth"]));
    }
}

#[test]
fn fatigue_and_stress_are_those_of_the_reference() {
    for case in list(&expected(), "conditions") {
        let of = |key: &str| number(&case[key]);
        let who = stats(&case["stats"]);
        let around = Surroundings { soothed: case["soothed"] == true, ..Default::default() };
        same(breaking(&who, 1.0), of("breaking"));
        same(virtue_share(&who), of("virtue"));
        let mut one = Condition {
            happiness: of("happiness"),
            fatigue: of("fatigue"),
            stress: of("stress"),
            resting: case["resting"] == true,
        };
        same(work_speed(of("level"), Some(50.0), &one), of("speed"));
        same(StressLevel::of(one.stress).refusal(Character::default()), of("refusal"));
        assert_eq!(one.needs_rest(), case["needs_rest"] == true);
        let mut shocked = one;
        shocked.shock(of("shock"), &who, &around);
        same(shocked.stress, of("shocked"));

        let mut rested = Condition { resting: true, ..one };
        rested.pass(rested.rest_hours(&who, &around) + 1e-9, false, &who, &around);
        assert!(!rested.needs_rest());

        one.pass(of("hours"), case["works"] == true, &who, &around);
        same(one.fatigue, of("fatigue_after"));
        same(one.stress, of("stress_after"));
    }
}

/// A hamlet of 30 inhabitants, one of whom is known, with enough huts and this much of each item.
fn hamlet(goods: &[(&str, i64)]) -> Domain {
    let content = Dweller { happiness: 55.0, ..Default::default() };
    Domain {
        home: Home { beds: vec![(30, 1.0)], ..Default::default() },
        stores: Stores {
            items: goods.iter().map(|(slug, count)| (item(slug), *count)).collect(),
            ..Default::default()
        },
        notables: vec![content.clone()],
        crowd: content,
        inhabitants: 29,
        meal: Meal::default(),
        pack: 0.0,
    }
}

#[test]
fn stale_food_goes_first_and_feeds_half_as_much() {
    let catalogue = catalogue();
    let (bread, milk) = (item("bread"), item("milk"));
    let mut stores = Stores {
        items: [(bread, 10), (milk, 4)].into(),
        stale: [(bread, 4), (milk, 4)].into(),
        ..Default::default()
    };
    // Six fresh and four stale, at half a part; the milk feeds half as much, but quenches as much.
    same(stores.parts(&catalogue, Need::Food), 3.0 + 1.0 + 0.6);
    same(stores.parts(&catalogue, Need::Drink), 2.0);
    stores.items.remove(&milk);
    // Four at a quarter, then two at a half.
    assert_eq!(stores.take(&catalogue, Need::Food, 2.0), (2.0, 1));
    assert_eq!((stores.used[&bread], stores.stale[&bread]), (6, 0));
}

#[test]
fn those_who_are_away_eat_from_their_pack_then_from_the_domain() {
    let catalogue = catalogue();
    let mut domain = hamlet(&[]);
    domain.notables[0].away = true;
    domain.pack = 1.5;
    domain.live(&catalogue, 24, || 1.0);
    same(domain.pack, 0.5);
    same(domain.daily(Need::Food), 29.0);
    // They alone are fed.
    let food = |one: &Dweller| one.satisfaction.get(Need::Food).unwrap();
    assert!(food(&domain.notables[0]) > food(&domain.crowd));
    domain.live(&catalogue, 24, || 1.0);
    same(domain.pack, 0.0);
    same(domain.daily(Need::Food), 30.0);
    same(food(&domain.notables[0]), food(&domain.crowd));
}

#[test]
fn people_eat_a_part_a_day_as_varied_as_they_can() {
    let catalogue = catalogue();
    let mut domain = hamlet(&[("bread", 100), ("fish", 100), ("apple", 5), ("beer", 10)]);
    domain.live(&catalogue, 24, || 1.0);
    // 30 parts: 1 of apple, the rest half bread, half fish, at half a part each.
    let used = |slug| domain.stores.used.get(&item(slug)).copied().unwrap_or(0);
    assert_eq!((used("apple"), used("beer"), used("wood")), (5, 10, 0));
    assert_eq!((used("bread"), used("fish")), (29, 29));
    // No more apples nor beer.
    let eaten = domain.crowd.satisfaction;
    same(eaten.get(Need::Food).unwrap(), 0.7);
    same(eaten.get(Need::Drink).unwrap(), 0.5);
    assert_eq!(eaten.get(Need::Warmth), None);
}

#[test]
fn nothing_is_lost_from_one_pass_to_the_next() {
    let catalogue = catalogue();
    let goods = [("bread", 40), ("meat", 40), ("milk", 30), ("fabric", 2)];
    let (mut at_once, mut by_hours) = (hamlet(&goods), hamlet(&goods));
    at_once.live(&catalogue, 60, || 1.0);
    for _ in 0..60 {
        by_hours.live(&catalogue, 1, || 1.0);
    }
    assert_eq!(at_once.stores, by_hours.stores);
    same(at_once.crowd.happiness, by_hours.crowd.happiness);
}

#[test]
fn three_weeks_away_leave_a_sad_domain_but_not_an_empty_one() {
    let mut domain = hamlet(&[]);
    domain.live(&catalogue(), 21 * 24, || 0.5);
    assert!((25.0..=31.0).contains(&domain.crowd.happiness), "{}", domain.crowd.happiness);
    assert_eq!((domain.inhabitants, domain.notables[0].gone), (29, false));
}

#[test]
fn misery_empties_a_domain_down_to_the_last_ones() {
    let mut domain = hamlet(&[]);
    domain.home = Home { beds: vec![(30, settings::TENT)], cold: true, ..Default::default() };
    domain.notables = vec![domain.notables[0].clone(); 12];
    domain.notables[0].lord = true;
    // Unlucky: everyone who may leave leaves.
    domain.live(&catalogue(), 60 * 24, || 0.0);
    let there = domain.notables.iter().filter(|one| !one.gone).count();
    assert_eq!(there as i32, settings::LAST_ONES + 1);
    assert!(!domain.notables[0].gone);
    assert_eq!(domain.inhabitants, 0);
}

#[test]
fn a_content_domain_fills_its_beds_and_no_more() {
    let catalogue = catalogue();
    let mut domain = hamlet(&[("bread", 9000), ("fish", 9000), ("apple", 9000)]);
    (domain.inhabitants, domain.home.beds) = (3, vec![(40, 1.0)]);
    let mut seed = 7_u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / f64::from(u32::MAX)
    };
    domain.live(&catalogue, 10 * 24, &mut random);
    assert!((12..=22).contains(&domain.inhabitants), "{}", domain.inhabitants);
    domain.live(&catalogue, 60 * 24, &mut random);
    // One bed is left for a child: a place for 25 people, half as many again with children.
    assert_eq!(domain.inhabitants, 38);
}

#[test]
fn the_seed_and_the_code_know_the_same_traits() {
    let traits = catalogue().traits;
    let all = Trait::OF_BIRTH.iter().chain(&Trait::AFFLICTIONS).chain(&Trait::VIRTUES);
    assert!(traits.iter().map(|rule| rule.kind).eq(all.copied()));
    assert!(traits.iter().all(|rule| rule.kind.is_affliction() == rule.cure.is_some()));
}

/// Numbers from 0 to 1 that always come the same.
fn lottery() -> impl FnMut() -> f64 {
    let mut seed = 7_u32;
    move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / (f64::from(u32::MAX) + 1.0)
    }
}

fn who(traits: &[Trait]) -> Character {
    traits.iter().copied().collect()
}

#[test]
fn people_are_born_with_one_or_two_traits_that_go_together() {
    let mut random = lottery();
    let births: Vec<Vec<Trait>> = (0..4000).map(|_| Character::at_birth(&[], &mut random)).collect();
    let twice = births.iter().filter(|traits| traits.len() == 2).count();
    assert!(births.iter().all(|traits| (1..=2).contains(&traits.len())));
    assert!((1800..2200).contains(&twice), "{twice}");
    for one in Trait::OF_BIRTH {
        let count = births.iter().filter(|traits| traits.contains(&one)).count();
        assert!((300..560).contains(&count), "{one:?}: {count}");
    }
    for (a, b) in [
        (Trait::Sociable, Trait::Solitary),
        (Trait::Glutton, Trait::Sober),
        (Trait::Hardy, Trait::Frail),
    ] {
        assert!(!births.iter().any(|traits| traits.contains(&a) && traits.contains(&b)));
    }
}

#[test]
fn traits_change_what_the_rules_say() {
    let stats = Stats::all(10);
    // Fatigue and stress after ten hours of work, then after two hours of rest.
    let day = |traits: &[Trait], others, wrath, away| {
        let character = who(traits);
        let around = Surroundings { character, others, wrath, away, soothed: false };
        let mut one = Condition { happiness: 50.0, fatigue: 0.0, stress: 0.0, resting: false };
        one.pass(10.0, true, &stats, &around);
        let mut rested = Condition { fatigue: 50.0, stress: 50.0, ..one };
        rested.pass(2.0, false, &stats, &around);
        [one.fatigue, one.stress, 50.0 - rested.fatigue, 50.0 - rested.stress]
    };
    let check = |given: [f64; 4], factors: [f64; 4]| {
        for ((value, ordinary), factor) in given.iter().zip(day(&[], 1, false, false)).zip(factors)
        {
            same(*value, ordinary * factor);
        }
    };
    check(day(&[Trait::Lazy], 1, false, false), [0.85, 1.0, 1.0, 1.0]);
    check(day(&[Trait::Hardy], 1, false, false), [1.0, 1.0, 1.2, 1.0]);
    check(day(&[Trait::Insomnia], 1, false, false), [1.0, 1.0, 0.7, 0.7]);
    check(day(&[Trait::Solitary], 0, false, false), [1.0, 1.0, 1.2, 1.2]);
    check(day(&[Trait::Solitary], 5, false, false), [1.0, 1.0, 0.8, 0.8]);
    check(day(&[Trait::Homesick], 1, false, true), [1.0, 2.0, 1.0, 1.0]);
    check(day(&[Trait::Homesick], 1, false, false), [1.0; 4]);
    check(day(&[Trait::Hardened], 1, true, false), [1.0, 0.8 * 1.1, 1.0, 1.0]);

    same(who(&[Trait::Lazy, Trait::Meticulous]).work_speed(false), 0.92 * 0.94);
    same(who(&[Trait::Distrust]).work_speed(false), 1.0);
    same(who(&[Trait::Distrust, Trait::Drunkenness]).work_speed(true), 0.85 * 0.9);
    let quality = |traits: &[Trait]| Making::new(10.0, 5.0).quality(who(traits), 0.5).unwrap();
    same(quality(&[Trait::Meticulous, Trait::Obsession]) - quality(&[]), 10.0);
    same(who(&[Trait::Curious, Trait::Inspired]).learning(true), 1.1 * 1.15);
    same(who(&[Trait::Curious, Trait::Despair]).learning(false), 0.7);
    same(forget(5000.0, 5000.0, 24.0, 10.0, who(&[Trait::Stubborn]).forgetting()), 4940.0);

    let resolute = who(&[Trait::Resolute]);
    same(StressLevel::of(79.0).refusal(resolute), 0.0);
    same(StressLevel::of(80.0).refusal(resolute), 0.5);
}

#[test]
fn a_trait_tells_what_it_changes() {
    assert_eq!(Trait::Lazy.effects(), [(Effect::Speed, -8.0), (Effect::Tiring, -15.0)]);
    let glutton = [(Effect::Food, 30.0), (Effect::VariedTable, 4.0)];
    assert_eq!(Trait::Glutton.effects(), glutton);
    assert_eq!(Trait::Distrust.effects(), [(Effect::TeamSpeed, -15.0)]);
    assert_eq!(Trait::Hardy.effects(), [(Effect::Recovery, 20.0)]);
    assert_eq!(Trait::Solitary.effects(), [
        (Effect::RestAlone, 20.0),
        (Effect::RestInCrowd, -20.0)
    ]);
    assert_eq!(Trait::Homesick.effects(), [(Effect::StressAway, 100.0)]);
    assert_eq!(Trait::Resolute.effects(), [(Effect::NeverRefuses, 0.0)]);
    // Without a rule yet.
    let mute: Vec<Trait> = Trait::all().filter(|one| one.effects().is_empty()).collect();
    assert_eq!(mute, [
        Trait::Brave,
        Trait::CarryingVoice,
        Trait::Frail,
        Trait::Haunted
    ]);
}

#[test]
fn at_the_table_everyone_has_their_ways() {
    let catalogue = catalogue();
    let goods = [("bread", 900), ("fish", 900), ("apple", 900), ("beer", 900)];
    let mut domain = hamlet(&goods);
    domain.inhabitants = 0;
    let one = |traits: &[Trait]| Dweller { character: who(traits), ..domain.notables[0].clone() };
    domain.notables =
        vec![one(&[]), one(&[Trait::Glutton]), one(&[Trait::Sober]), one(&[Trait::Drunkenness])];
    domain.live(&catalogue, 100 * 24, || 1.0);
    let used = |slug| domain.stores.used.get(&item(slug)).copied().unwrap_or(0);
    // Half a part a loaf and a fish, a fifth an apple: a third of the food each.
    let eaten = 100.0 * (1.0 + 1.3 + 0.85 + 1.0) / 3.0;
    assert!((used("bread") as f64 - eaten * 2.0).abs() <= 1.0, "{}", used("bread"));
    assert_eq!(used("beer"), 100 * (1 + 1 + 3));
    let happiness: Vec<f64> = domain.notables.iter().map(|one| one.happiness).collect();
    assert!((happiness[1] - happiness[0] - 4.0).abs() < 0.01, "{happiness:?}");
    assert!((happiness[2] - happiness[0]).abs() < 0.01, "{happiness:?}");
}

#[test]
fn hours_in_crisis_are_counted_from_eighty_of_stress() {
    let (stats, around) = (Stats::all(10), Surroundings::default());
    let hours = |stress, works, hours: f64| {
        let mut at_once = Condition { happiness: 50.0, fatigue: 0.0, stress, resting: false };
        let mut by_parts = at_once;
        let all = at_once.pass(hours, works, &stats, &around);
        let parts = (0..8).map(|_| by_parts.pass(hours / 8.0, works, &stats, &around)).sum();
        same(all, parts);
        all
    };
    same(hours(20.0, true, 10.0), 0.0);
    same(hours(85.0, true, 10.0), 10.0);
    same(hours(100.0, true, 0.0), 0.0);
    // 0.35 an hour up, 0.6 down.
    same(hours(76.5, true, 14.0), 4.0);
    same(hours(83.0, false, 14.0), 5.0);
}

#[test]
fn a_crisis_leaves_a_mark_that_fits_it() {
    let stats = Stats::all(11);
    let mut random = lottery();
    let mut marks = |character, causes| -> Vec<Trait> {
        let one = |_| mark_of_crisis(&stats, character, causes, &mut random);
        (0..2000).filter_map(one).collect()
    };
    let nothing = Character::default();
    let overworked = marks(nothing, Causes::default());
    assert_eq!(overworked.len(), 2000);
    let virtues = overworked.iter().filter(|one| !one.is_affliction()).count();
    assert!((370..490).contains(&virtues), "a virtue in about one case out of five: {virtues}");
    assert!(!overworked.contains(&Trait::Despair) && !overworked.contains(&Trait::Melancholy));
    let all = Causes { hungry_or_cold: true, long_misery: true, same_task: true, grief: true };
    let marked = marks(nothing, all);
    for one in [Trait::Despair, Trait::Melancholy, Trait::Obsession, Trait::Wrath] {
        assert!(marked.contains(&one));
    }
    // Never twice the same, and never a third.
    let wrathful = marks(who(&[Trait::Wrath]), Causes::default());
    assert!(wrathful.len() == 2000 && !wrathful.contains(&Trait::Wrath));
    assert!(marks(who(&[Trait::Wrath, Trait::Drunkenness]), all).is_empty());
}

#[test]
fn an_affliction_needs_a_place_to_heal() {
    assert_eq!(cure_days(0.0, 20.0), None);
    assert_eq!(cure_days(0.5, 0.0), Some(21.0));
    assert_eq!(cure_days(0.5, 7.5), Some(14.0));
    assert_eq!(cure_days(0.8, 20.0), Some(7.0));
}

#[test]
fn causes_account_for_the_whole_number() {
    let catalogue = catalogue();
    let mut random = lottery();
    let total = |causes: &[Cause]| causes.iter().map(|cause| cause.value).sum::<f64>();
    for case in 0..500 {
        let character: Character = Trait::all().filter(|_| random() < 0.2).collect();
        let condition = Condition {
            happiness: 100.0 * random(),
            fatigue: 100.0 * random(),
            stress: 100.0 * random(),
            resting: false,
        };
        let stats = Stats::at_birth(&mut random);

        // Happiness.
        let mut had = Satisfaction::default();
        for need in Need::ALL {
            if random() < 0.9 {
                had.set(need, random());
            }
        }
        let meal = Meal { ration: random(), kinds: (random() * 5.0) as usize };
        let (rank, settler) = ((random() * 4.0) as i16, random() < 0.5);
        let causes = happiness_causes(&catalogue.needs, &had, rank, settler, character, meal);
        let bonus = character.happiness(meal.kinds);
        let aimed = happiness_aimed(&catalogue.needs, &had, rank, settler, bonus, meal.ration);
        same((100.0 + total(&causes)).clamp(0.0, 100.0), aimed);

        // Speed.
        let (level, team, teaches) = (20.0 * random(), random() < 0.5, random() < 0.5);
        let causes = speed_causes(level, Some(50.0), &condition, character, team, teaches);
        let product: f64 = causes.iter().map(|cause| 1.0 + cause.value / 100.0).product();
        let speed = speed_at_work(level, Some(50.0), &condition, character, team, teaches);
        same(product.max(settings::SLOWEST), speed);

        // Stress, far from both ends.
        let around = Surroundings {
            character,
            soothed: random() < 0.5,
            others: case % 7,
            wrath: random() < 0.5,
            away: random() < 0.5,
        };
        for works in [true, false] {
            let mut after = Condition { stress: 50.0, ..condition };
            after.pass(1.0, works, &stats, &around);
            let causes = stress_causes(&condition, works, &stats, &around);
            same(50.0 + total(&causes) / 24.0, after.stress);
        }
    }
}

#[test]
fn only_what_weighs_is_told() {
    let cause = |why, value| Cause { why, value };
    let causes = vec![
        cause(Why::Tool, 0.0),
        cause(Why::Level, 12.0),
        cause(Why::Mood, -30.0),
        cause(Why::Fatigue, -5.0),
        cause(Why::Stress, -15.0),
    ];
    let told = Explained::new(80.0, causes).causes;
    assert_eq!(told.iter().map(|cause| cause.why).collect::<Vec<_>>(), [
        Why::Mood,
        Why::Stress,
        Why::Level
    ]);
}

/// The table « Ce que donne le simulateur » of the rules.
#[test]
fn a_career_takes_the_days_of_the_reference() {
    let catalogue = catalogue();
    let smithing = catalogue.by_slug("smithing").unwrap();
    let blacksmith = catalogue.trades.values().find(|trade| trade.main == Some(smithing.id));
    let good = Some(Master { presence: 14, level: 16.0, patient: false });
    for (stat, master, expected) in [
        (11, None, [Some(4.0), Some(58.0), Some(292.0), None]),
        (11, good, [Some(3.0), Some(49.0), Some(272.0), None]),
        (16, None, [Some(3.0), Some(37.0), Some(186.0), Some(595.0)]),
        (16, good, [Some(2.0), Some(30.0), Some(171.0), Some(578.0)]),
    ] {
        let birth = Stats::all(stat);
        let hours = hours_a_day(60.0, &birth, &Surroundings::default());
        let learner = Learner {
            birth,
            now: birth,
            trade: *blacksmith.unwrap(),
            character: Character::default(),
        };
        let levels = [5.0, 10.0, 15.0, 20.0];
        let known = Hours::new();
        let days = days_to(&catalogue, &known, smithing, &learner, 18.0, hours, master, levels);
        assert_eq!(days, expected);
    }
}

#[test]
fn children_and_deaths_are_those_of_the_reference() {
    let expected = expected();
    for case in list(&expected, "families") {
        let mut draws = list(case, "draws").map(number);
        let (father, mother) = (stats(&case["father"]), stats(&case["mother"]));
        let child = Stats::inherited(&father, &mother, || draws.next().unwrap());
        assert_eq!(child, stats(&case["child"]));
    }
    for case in list(&expected, "deaths") {
        same(dying(number(&case["age"])), number(&case["chance"]));
    }
}

#[test]
fn half_of_the_traits_of_a_child_come_from_the_parents() {
    let mut random = lottery();
    let parents = [Trait::Sober, Trait::Hardy, Trait::Frail];
    let births: Vec<Vec<Trait>> =
        (0..4000).map(|_| Character::at_birth(&parents, &mut random)).collect();
    let drawn = births.iter().map(Vec::len).sum::<usize>() as f64;
    let theirs = births.iter().flatten().filter(|one| parents.contains(one)).count() as f64;
    // One in two, and those that the lottery gives: 3 in 14 of the other half.
    assert!((0.58..0.63).contains(&(theirs / drawn)), "{}", theirs / drawn);
    let both = |a, b| births.iter().any(|one| one.contains(&a) && one.contains(&b));
    assert!(!both(Trait::Hardy, Trait::Frail) && !both(Trait::Sober, Trait::Glutton));
}

#[test]
fn couples_and_children_wait_for_the_right_moment() {
    let man = Relative { id: 1, age: 30.0, man: true, happiness: 60.0, ..Default::default() };
    let woman = Relative { id: 2, age: 26.0, man: false, ..man.clone() };
    assert!(man.suits(&woman) && woman.suits(&man));
    let but = |change: fn(&mut Relative)| {
        let mut other = woman.clone();
        change(&mut other);
        man.suits(&other)
    };
    assert!(!but(|one| one.age = 19.0));
    assert!(!but(|one| one.age = 41.0));
    assert!(!but(|one| one.happiness = 49.0));
    assert!(!but(|one| one.lord = true));
    assert!(!but(|one| one.man = true));
    assert!(!but(|one| one.partner = Some(9)));
    assert!(!but(|one| one.father = Some(1)));
    assert!(!but(|one| (one.partner, one.widowed) = (Some(9), Some(1.0))));
    assert!(but(|one| (one.partner, one.widowed) = (Some(9), Some(2.0))));
    let [brother, sister] = [&man, &woman].map(|one| Relative { mother: Some(7), ..one.clone() });
    assert!(!brother.suits(&sister));

    let mother = Relative { partner: Some(1), ..woman.clone() };
    assert!(mother.may_bear(&man, &[2.0, 5.0], 0.5));
    assert!(!mother.may_bear(&man, &[1.0], 1.0));
    assert!(!mother.may_bear(&man, &[3.0, 6.0, 9.0], 1.0));
    assert!(!mother.may_bear(&man, &[], 0.4));
    assert!(!woman.may_bear(&man, &[], 1.0));

    // Four places, six people with a name at most.
    assert!(room_for_a_child(100, 5, 101) && !room_for_a_child(100, 6, 101));
    assert!(!room_for_a_child(100, 0, 100));
    assert!(worth_a_warning(49.9, 50.0) && !worth_a_warning(50.0, 57.9));
}

#[test]
fn a_family_leaves_together_and_never_among_the_last_ones() {
    let mut domain = hamlet(&[]);
    let unhappy = Dweller { unhappy_days: 60.0, ..Default::default() };
    let of = |household, child| Dweller { household, child, ..unhappy.clone() };
    domain.notables = vec![unhappy.clone(); 5];
    domain.notables.extend([of(8, false), of(8, false), of(8, true)]);
    // Only the last grown-up is unlucky.
    let mut turn = 0;
    domain.live(&catalogue(), 1, || {
        turn += 1;
        if turn == 7 { 0.0 } else { 1.0 }
    });
    assert!(domain.notables[..5].iter().all(|one| !one.gone));
    assert!(domain.notables[5..].iter().all(|one| one.gone));

    domain.notables[0].gone = true;
    domain.notables[5..].iter_mut().for_each(|one| one.gone = false);
    domain.live(&catalogue(), 24, || 0.0);
    let there = domain.notables.iter().filter(|one| !one.gone && !one.child).count();
    assert!(there as i32 >= settings::LAST_ONES, "{there}");
}
