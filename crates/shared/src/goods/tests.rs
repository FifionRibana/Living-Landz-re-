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
