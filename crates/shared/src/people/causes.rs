//! Why a number is what it is. The server sends these with the number, for the player to read.

use serde::{Deserialize, Serialize};

use super::settings::*;
use super::{
    Character, Condition, Meal, Need, NeedRule, Satisfaction, Stats, StressLevel, Surroundings,
    Trait, tool_factor,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    Need(Need),
    Trait(Trait),
    EmptyBelly,
    Settler,
    Level,
    Tool,
    Material,
    Teaching,
    Mood,
    Stress,
    Fatigue,
    Work,
    Rest,
    Will,
    /// A tavern, a temple or baths at hand.
    Places,
    /// Someone full of wrath on the cell.
    WrathNearby,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cause {
    pub why: Why,
    pub value: f64,
}

/// A number, and what weighs most on it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Explained {
    pub value: f64,
    pub causes: Vec<Cause>,
}

impl Explained {
    pub fn new(value: f64, mut causes: Vec<Cause>) -> Self {
        // Less than half a point reads as nothing.
        causes.retain(|cause| cause.value.abs() >= 0.5);
        causes.sort_by(|a, b| b.value.abs().total_cmp(&a.value.abs()));
        causes.truncate(CAUSES_TOLD);
        Self { value, causes }
    }
}

/// Points of happiness lost or won: from 100, they lead to the happiness aimed at.
pub fn happiness_causes(
    rules: &[NeedRule],
    satisfaction: &Satisfaction,
    rank: i16,
    settler: bool,
    character: Character,
    meal: Meal,
) -> Vec<Cause> {
    let known = |rule: &&NeedRule| satisfaction.get(rule.need).is_some();
    let expected = |rule: &&NeedRule| rule.expected_from <= rank;
    let wanted: f64 = rules.iter().filter(known).filter(expected).map(|rule| rule.weight).sum();
    let mut causes: Vec<Cause> = rules
        .iter()
        .filter_map(|rule| {
            let satisfied = satisfaction.get(rule.need)?;
            let value = if rule.expected_from <= rank {
                -100.0 * rule.weight * (1.0 - satisfied) / wanted
            } else {
                UNEXPECTED * rule.weight * satisfied
            };
            Some(Cause { why: Why::Need(rule.need), value })
        })
        .collect();
    let aimed = |causes: &[Cause]| 100.0 + causes.iter().map(|cause| cause.value).sum::<f64>();
    let lack = CONTENT - aimed(&causes);
    if settler && lack > 0.0 {
        causes.push(Cause { why: Why::Settler, value: lack / 2.0 });
    }
    let moods = character.moods(meal.kinds);
    causes.extend(moods.map(|(one, value)| Cause { why: Why::Trait(one), value }));
    let excess = aimed(&causes) - (EMPTY_BELLY.0 + EMPTY_BELLY.1 * meal.ration);
    if excess > 0.0 {
        causes.push(Cause { why: Why::EmptyBelly, value: -excess });
    }
    causes
}

/// Percents more or fewer, each on top of the others. Without any, the speed is 1.
pub fn speed_causes(
    level: f64,
    tool: f64,
    condition: &Condition,
    character: Character,
    team: bool,
    teaches: bool,
) -> Vec<Cause> {
    let mood = condition.mood_speed();
    let stress = StressLevel::of(condition.stress).speed();
    // Only the worst of the two counts.
    let feeling = if mood < stress { (Why::Mood, mood) } else { (Why::Stress, stress) };
    let mut factors = vec![
        (Why::Level, 0.6 + 0.06 * level),
        (Why::Tool, tool_factor(tool)),
        feeling,
        (Why::Fatigue, condition.tired_speed()),
        (Why::Teaching, if teaches { TEACHING_SPEED } else { 1.0 }),
    ];
    factors.extend(character.speeds(team).map(|(one, factor)| (Why::Trait(one), factor)));
    let percents = |(why, factor)| Cause { why, value: 100.0 * (factor - 1.0) };
    factors.into_iter().map(percents).collect()
}

/// Points of quality: their sum is the quality.
pub fn quality_causes(
    level: f64,
    threshold: f64,
    material: f64,
    character: Character,
) -> Vec<Cause> {
    let mut causes = vec![
        Cause { why: Why::Level, value: 0.7 * (30.0 + 4.0 * (level - threshold)) },
        Cause { why: Why::Material, value: 0.3 * material },
    ];
    let points = character.qualities();
    causes.extend(points.map(|(one, value)| Cause { why: Why::Trait(one), value }));
    causes
}

/// Points of stress that a day at work brings, or that a day of rest takes away.
pub fn stress_causes(
    condition: &Condition,
    works: bool,
    now: &Stats,
    around: &Surroundings,
) -> Vec<Cause> {
    let will = f64::from(now.will);
    let (first, factors) = if works {
        let mut factors = vec![
            (Why::Will, 1.5 - will / 20.0),
            (Why::Mood, condition.mood_stress()),
            (Why::WrathNearby, around.wrath_burden()),
        ];
        factors.extend(around.burdens().map(|(one, factor)| (Why::Trait(one), factor)));
        (Cause { why: Why::Work, value: 24.0 * STRESSING }, factors)
    } else {
        let mut factors = vec![
            (Why::Will, 0.75 + will / 40.0),
            (Why::Mood, 0.5 + condition.happiness / 100.0),
            (Why::Places, around.places()),
        ];
        factors.extend(around.rests().map(|(one, factor)| (Why::Trait(one), factor)));
        (Cause { why: Why::Rest, value: -24.0 * CALMING }, factors)
    };
    let mut total = first.value;
    let mut causes = vec![first];
    for (why, factor) in factors {
        causes.push(Cause { why, value: total * (factor - 1.0) });
        total *= factor;
    }
    causes
}
