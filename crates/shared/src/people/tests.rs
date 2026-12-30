//! The rules against the results of the reference: see `tests/data/people.py`.

use std::collections::HashMap;

use serde_json::Value;

use super::*;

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
    Catalogue::new(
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
    )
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
        };
        let master = case["master"].as_array().map(|master| Master {
            presence: master[0].as_i64().unwrap() as i32,
            level: number(&master[1]),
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
        same(forget(given[0], given[1], given[2], given[3]), number(&case["left"]));
    }
}

#[test]
fn work_is_that_of_the_reference() {
    for case in list(&expected(), "working") {
        let (level, quality) = (number(&case["level"]), number(&case["quality"]));
        same(work_speed(level, quality), number(&case["speed"]));
        match work_quality(level, number(&case["threshold"]), quality) {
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
