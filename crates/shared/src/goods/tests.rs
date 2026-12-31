//! The rules against the results of the reference: see `tests/data/goods.py`.

use serde_json::Value;

use super::*;
use crate::people::{Character, Why, settings::NO_TOOL};

fn file() -> Value {
    serde_json::from_str(include_str!("../../tests/data/goods.json")).unwrap()
}

fn same(a: f64, b: &Value) {
    assert!((a - b.as_f64().unwrap()).abs() < 1e-6, "{a} {b}");
}

#[test]
fn quality_and_its_causes_are_those_of_the_reference() {
    let nobody = Character::default();
    for case in file()["making"].as_array().unwrap() {
        let number = |i: usize| case["in"][i].as_f64().unwrap();
        let making = Making {
            level: number(0),
            threshold: number(1),
            material: number(2),
            tool: Some(number(3)),
            workshop: number(4),
            pace: Pace::from_slug(case["pace"].as_str().unwrap()).unwrap(),
        };
        match making.quality(nobody, number(5)) {
            Some(quality) => same(quality, &case["quality"]),
            None => assert!(case["quality"].is_null()),
        }
        for (name, wanted) in case["causes"].as_object().unwrap() {
            let why = match name.as_str() {
                "niveau" => Why::Level,
                "matière" => Why::Material,
                "outil" => Why::Tool,
                "atelier" => Why::Workshop,
                _ => Why::Pace,
            };
            let causes = making.causes(nobody);
            let cause = causes.iter().find(|cause| cause.why == why).unwrap();
            // The reference rounds them.
            assert!((cause.value - wanted.as_f64().unwrap()).abs() < 0.051);
        }
    }
}

#[test]
fn use_is_that_of_the_reference() {
    for case in file()["using"].as_array().unwrap() {
        let number = |key: &str| case[key].as_f64().unwrap();
        let (quality, condition) = (number("quality"), number("condition"));
        let felt = value(quality, condition);
        same(felt, &case["value"]);
        same(effect(felt), &case["effect"]);
        let (class, material) = (case["class"].as_str().unwrap(), case["material"].as_str().unwrap());
        same(wear(class, condition, quality, number("amount"), material), &case["left"]);
    }
}

#[test]
fn the_figures_of_the_rules_are_met() {
    // A bad tool slows by 15 % at most, a very good one speeds up by 20 %.
    assert_eq!([0.0, 50.0, 100.0].map(effect), [0.85, 1.0, 1.2]);
    assert!(NO_TOOL < effect(0.0));
    // Never repaired, used fifteen hours a day: an iron pickaxe, and a good one of steel.
    let days = |quality, material| {
        (1..).find(|&day| wear("tool", 100.0, quality, f64::from(day) * 15.0, material) == 0.0)
    };
    assert_eq!([days(50.0, "iron"), days(80.0, "steel")], [Some(40), Some(87)]);

    // The same iron pickaxe, repaired at half of its condition by an ordinary smith.
    let (mut condition, mut max, mut days) = (100.0, 100.0, 0);
    while max >= WEAR.repair.retire_below {
        days += 1;
        condition = wear("tool", condition, 50.0, 15.0, "iron");
        if condition < WEAR.repair.auto_below {
            condition = repair(condition, max, 9.0, 5.0).unwrap().condition;
            max = condition;
        }
    }
    assert_eq!(days, 99);

    // Never maintained: worn, leaking, closed.
    let closing = |materials| {
        let (mut condition, mut found) = (100.0, vec![]);
        for day in 1.. {
            let winter = is_winter(10.0, f64::from(day));
            let before = building_level(condition).from;
            condition = weather(condition, materials, 1.0, true, winter, 0);
            if building_level(condition).from != before {
                found.push(day);
            }
            if condition == 0.0 {
                return found;
            }
        }
        unreachable!()
    };
    use crate::kit::{Roof::*, Wall::*};
    assert_eq!(closing((Wood, Thatch)), [125, 197, 266]);
    assert_eq!(closing((HalfTimber, Tile)), [259, 384, 503]);
    assert_eq!(closing((Granite, Slate)), [474, 725, 955]);
}

#[test]
fn repairs_are_those_of_the_reference() {
    for case in file()["repairing"].as_array().unwrap() {
        let number = |i: usize| case["in"][i].as_f64().unwrap();
        match repair(number(0), number(1), number(2), number(3)) {
            Some(done) => {
                same(done.condition, &case["out"][0]);
                same(done.time, &case["out"][2][0]);
                same(done.material, &case["out"][2][1]);
            }
            None => assert!(case["out"].is_null()),
        }
    }
}

#[test]
fn buildings_wear_out_as_in_the_reference() {
    use crate::kit::{Roof, Wall};
    for case in file()["buildings"].as_array().unwrap() {
        let number = |key: &str| case[key].as_f64().unwrap();
        let (word, yes) = (|key: &str| case[key].as_str().unwrap(), |key: &str| case[key] == true);
        let materials = (Wall::named(word("wall")).unwrap(), Roof::named(word("roof")).unwrap());
        let (condition, days) = (number("condition"), number("days"));
        let storms = number("storms") as u32;
        let left = weather(condition, materials, days, yes("lived_in"), yes("winter"), storms);
        same(left, &case["left"]);
        assert_eq!(building_level(condition).slug, word("level"));
        assert_eq!(f64::from(ruin(days)), number("lost"));
    }
    for (day, winter) in file()["winters"].as_array().unwrap().iter().enumerate() {
        assert_eq!(is_winter(10.0, day as f64), *winter, "{day}");
    }
}

#[test]
fn goods_keep_as_in_the_reference() {
    for case in file()["keeping"].as_array().unwrap() {
        let number = |key: &str| case[key].as_f64().unwrap();
        let place = place_factor(case["place"].as_str().unwrap(), case["group"].as_str());
        let days = number("days") * season_factor(number("temperature"));
        let left = keep(number("freshness"), number("per_day"), place * number("leak"), days);
        same(left, &case["left"]);
        same(nourishes(left), &case["feeds"]);
    }
}

/// The table of the rules: the days that goods stay fresh, brought in on the first of October.
#[test]
fn goods_keep_as_long_as_the_rules_say() {
    use crate::BuildingTypeEnum::{Entrepot, Glaciere, GrenierSilo};
    let days = |per_day, group, places: &[_]| {
        let places: Vec<_> = places.iter().map(|&kind| (kind, 100.0)).collect();
        let place = best_place(&places, Some(group));
        let mut fresh = 100.0;
        (0..720).take_while(|day| {
            let was = fresh;
            let today = f64::from((274 + day) % 365);
            fresh = keep(fresh, per_day, place, seasoned_days(10.0, today, 1.0));
            was >= 50.0
        }).count()
    };
    let all = |per_day, group| {
        [&[][..], &[Entrepot], &[GrenierSilo], &[Glaciere]].map(|places| days(per_day, group, places))
    };
    assert_eq!(all(0.002, "grain"), [165, 288, 720, 720]);
    assert_eq!(all(0.02, "legume"), [13, 26, 58, 106]);
    assert_eq!(all(0.12, "fruit"), [3, 5, 6, 14]);
    assert_eq!(all(0.3, "viande"), [1, 2, 3, 14]);
}

#[test]
fn goods_go_to_the_best_place() {
    use crate::BuildingTypeEnum::{Entrepot, Forge, Glaciere, GrenierSilo};
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
    near(best_place(&[(Forge, 100.0)], None), 2.0);
    let all = [(Entrepot, 100.0), (GrenierSilo, 100.0), (Glaciere, 100.0)];
    near(best_place(&all, None), 0.3);
    near(best_place(&all, Some("viande")), 0.12);
    // Wheat likes the granary, even when it leaks a little.
    near(best_place(&all[..2], Some("grain")), 0.35);
    near(best_place(&[(GrenierSilo, 30.0)], Some("grain")), 0.35 * 1.15);
    // A closed warehouse is no better than outside.
    near(best_place(&[(Entrepot, 0.0)], None), 2.0);
}

#[test]
fn the_seasons_add_up() {
    // Ten days at the end of July, then two and a half with the frost of January.
    assert!((seasoned_days(10.0, 205.0, 10.0) - 14.0).abs() < 1e-9);
    assert!((seasoned_days(5.0, 19.0, 2.5) - 0.875).abs() < 1e-9);
    assert_eq!(seasoned_days(10.0, 100.0, 0.0), 0.0);
}

#[test]
fn one_knows_when_goods_will_be_lost() {
    // Mild days outside: 24 a day.
    assert!((days_left(60.0, 0.12, 2.0, 12.0, 110.0) - 2.5).abs() < 1e-9);
    // As long as they do keep, through the seasons.
    let days = days_left(100.0, 0.02, 1.0, 10.0, 274.0);
    let lost = keep(100.0, 0.02, 1.0, seasoned_days(10.0, 274.0 + days.floor(), days.floor()));
    assert!(days > 50.0 && lost > 0.0 && lost < 2.8, "{days} {lost}");
    assert_eq!(days_left(100.0, 0.0, 2.0, 10.0, 0.0), 365.0);
}

#[test]
fn three_tenths_of_what_rots_make_manure() {
    assert_eq!([(10, 0.0), (10, 0.99), (7, 0.0), (7, 0.95), (0, 0.99)].map(|(n, c)| manure(n, c)), [3, 3, 2, 3, 0]);
}

#[test]
fn an_object_is_not_repaired_for_nothing() {
    // As long as it is worth it, the wish of the player is all that counts.
    assert!(needs_repair(49.0, WEAR.repair.retire_below, WEAR.repair.auto_below));
    assert!(!needs_repair(50.0, 100.0, 50.0));
    assert!(!needs_repair(44.0, 45.0, 50.0));
    assert!(!needs_repair(0.0, 100.0, 0.0));
}

#[test]
fn a_part_of_a_good_leaves_the_rest_for_the_next_time() {
    let near = |(whole, left): (i32, f64), wanted: (i32, f64)| {
        assert!(whole == wanted.0 && (left - wanted.1).abs() < 1e-6, "{whole} {left}");
    };
    near(draw(0.0, 0.25), (1, 0.75));
    near(draw(0.75, 0.25), (0, 0.5));
    near(draw(0.5, 2.2), (2, 0.3));
    near(draw(0.3, 0.3), (0, 0.0));
    near(draw(0.0, 0.0), (0, 0.0));
}

#[test]
fn a_work_without_a_tool_is_never_better_than_with_a_bad_one() {
    let nobody = Character::default();
    let with = |tool| Making { tool, ..Making::new(5.0, 2.0) }.quality(nobody, 0.5).unwrap();
    assert!(with(None) <= with(Some(0.0)));
    assert!(with(Some(0.0)) < with(Some(80.0)));
}

#[test]
fn a_masterwork_is_rare_and_well_made() {
    assert_eq!(masterwork(79.9, 0.0), None);
    assert_eq!(masterwork(80.0, 0.02), None);
    assert_eq!(masterwork(80.0, 0.019), Some(90.0));
    assert_eq!(masterwork(95.0, 0.0), Some(100.0));
}

#[test]
fn each_takes_the_best_tool_left() {
    let tool = |id, quality, holder, chosen| Tool {
        id,
        item: 1,
        quality,
        condition: 100.0,
        holder,
        chosen,
        busy: holder.is_some(),
    };
    let got = |people: &[u64], tools: &[Tool]| -> Vec<Option<u64>> {
        share_tools(people, tools).iter().map(|tool| tool.map(|tool| tool.id)).collect()
    };
    let tools = [tool(1, 40.0, None, false), tool(2, 70.0, None, false)];
    assert_eq!(got(&[7, 8, 9], &tools), [Some(2), Some(1), None]);
    // Alike: the one in hand.
    let tools = [tool(1, 50.0, None, false), tool(2, 50.0, Some(8), false)];
    assert_eq!(got(&[8, 7], &tools), [Some(2), Some(1)]);
    // What the player gave stays where it is, even worse than another.
    let tools = [tool(1, 90.0, None, false), tool(2, 10.0, Some(8), true)];
    assert_eq!(got(&[7, 8], &tools), [Some(1), Some(2)]);
    assert_eq!(got(&[7], &tools[1..]), [None]);
    // Someone else works with it; and one worn out is of no use.
    let worn = Tool { condition: 0.0, ..tool(3, 90.0, None, false) };
    assert_eq!(got(&[7], &[tool(1, 90.0, Some(8), false), worn]), [None]);
    let put_down = Tool { busy: false, ..tool(1, 90.0, Some(8), false) };
    assert_eq!(got(&[7], &[put_down]), [Some(1)]);
}
