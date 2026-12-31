use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use super::Catalogue;
use crate::goods::WEAR;
use super::settings::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Need {
    Food,
    Drink,
    Housing,
    Clothing,
    Warmth,
    Faith,
    Care,
    Leisure,
}

impl Need {
    pub const ALL: [Self; 8] = [
        Self::Food,
        Self::Drink,
        Self::Housing,
        Self::Clothing,
        Self::Warmth,
        Self::Faith,
        Self::Care,
        Self::Leisure,
    ];

    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "food" => Self::Food,
            "drink" => Self::Drink,
            "housing" => Self::Housing,
            "clothing" => Self::Clothing,
            "warmth" => Self::Warmth,
            "faith" => Self::Faith,
            "care" => Self::Care,
            "leisure" => Self::Leisure,
            _ => return None,
        })
    }
}

/// What the table `units.needs` says of a need.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NeedRule {
    pub id: i16,
    pub need: Need,
    pub weight: f64,
    /// The rank of the domain that makes people expect it: 0 for a hamlet.
    pub expected_from: i16,
}

/// What an item brings to a need.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Good {
    pub item: i32,
    pub need: Need,
    pub parts: f64,
    /// The kind of food; empty for the rest.
    pub group: String,
}

/// From 0 to 1 for each need, in the order of `Need::ALL`. Nothing for a need that does not count
/// at the moment, such as warmth in summer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Satisfaction([Option<f64>; 8]);

impl Satisfaction {
    pub fn get(&self, need: Need) -> Option<f64> {
        self.0[need as usize]
    }

    pub fn set(&mut self, need: Need, value: f64) {
        self.0[need as usize] = Some(value.clamp(0.0, 1.0));
    }

    pub fn with(mut self, need: Need, value: f64) -> Self {
        self.set(need, value);
        self
    }
}

/// Eating: quantity first, then variety. Four kinds of food make a good table.
pub fn table(ration: f64, kinds: usize) -> f64 {
    if ration <= 0.0 {
        return 0.0;
    }
    ration.min(1.0) * (0.55 + 0.15 * kinds.saturating_sub(1) as f64).min(1.0)
}

/// The happiness that the needs lead to. A need that the rank does not make people expect is
/// never a lack, only a plus. `bonus`: points more or fewer. `ration`: the share eaten; nobody is
/// happy on an empty belly.
pub fn happiness_aimed(
    rules: &[NeedRule],
    satisfaction: &Satisfaction,
    rank: i16,
    settler: bool,
    bonus: f64,
    ration: f64,
) -> f64 {
    let (mut wanted, mut filled, mut extra) = (0.0, 0.0, 0.0);
    for rule in rules {
        let Some(satisfied) = satisfaction.get(rule.need) else {
            continue;
        };
        if rule.expected_from <= rank {
            wanted += rule.weight;
            filled += rule.weight * satisfied;
        } else {
            extra += UNEXPECTED * rule.weight * satisfied;
        }
    }
    let mut aimed = if wanted > 0.0 { 100.0 * filled / wanted } else { 0.0 } + extra;
    if settler && aimed < CONTENT {
        aimed += (CONTENT - aimed) / 2.0;
    }
    (aimed + bonus).min(EMPTY_BELLY.0 + EMPTY_BELLY.1 * ration).clamp(0.0, 100.0)
}

/// The expected needs that lack something, the one that weighs most first.
pub fn lacks<'a>(rules: &'a [NeedRule], had: &Satisfaction, rank: i16) -> Vec<&'a NeedRule> {
    let lack = |rule: &NeedRule| rule.weight * (1.0 - had.get(rule.need).unwrap_or(1.0));
    let mut lacks: Vec<&NeedRule> = rules
        .iter()
        .filter(|rule| rule.expected_from <= rank && lack(rule) > 0.5)
        .collect();
    lacks.sort_by(|a, b| lack(b).total_cmp(&lack(a)));
    lacks
}

/// Happiness follows with a few days of delay.
pub fn happiness_after(happiness: f64, aimed: f64, days: f64) -> f64 {
    aimed + (happiness - aimed) * (1.0 - HAPPINESS_PER_DAY).powf(days)
}

/// Chance of leaving within these days, after `unhappy_days` of misery, when `there` people are.
pub fn leaving(unhappy_days: f64, there: i32, days: f64) -> f64 {
    if unhappy_days < LEAVE_AFTER_DAYS || there <= LAST_ONES {
        0.0
    } else {
        1.0 - (1.0 - LEAVE_PER_DAY).powf(days)
    }
}

/// What an item that is no longer fresh is still worth: only food is worth less.
fn stale_value(need: Need) -> f64 {
    if need == Need::Food { WEAR.freshness.stale_food_value } else { 1.0 }
}

/// What a domain has to live on. Items are whole; what is left of one that was started is kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stores {
    pub items: BTreeMap<i32, i64>,
    /// How many of them are no longer fresh: they are used first, and feed less.
    pub stale: HashMap<i32, i64>,
    /// Parts left of started items, by need and group.
    pub started: BTreeMap<(Need, String), f64>,
    /// Items used since the beginning.
    pub used: HashMap<i32, i64>,
}

impl Stores {
    /// All the parts there are for a need.
    pub fn parts(&self, catalogue: &Catalogue, need: Need) -> f64 {
        let whole = catalogue.goods.iter().filter(|good| good.need == need).map(|good| {
            let count = |items: Option<&i64>| items.copied().unwrap_or(0) as f64;
            let (all, stale) = (count(self.items.get(&good.item)), count(self.stale.get(&good.item)));
            good.parts * (all - stale * (1.0 - stale_value(need)))
        });
        let started = self.started.iter().filter(|((of, _), _)| *of == need);
        whole.sum::<f64>() + started.map(|(_, parts)| parts).sum::<f64>()
    }

    /// Use up to `wanted` parts for a need, as evenly as possible between the groups. Gives what
    /// was there and from how many groups.
    pub fn take(&mut self, catalogue: &Catalogue, need: Need, wanted: f64) -> (f64, usize) {
        const NOTHING: f64 = 1e-9;
        let goods: Vec<&Good> = catalogue.goods.iter().filter(|good| good.need == need).collect();
        let mut groups: BTreeSet<&str> = goods.iter().map(|good| good.group.as_str()).collect();
        let mut from = BTreeSet::new();
        let mut left = wanted;
        while left > NOTHING && !groups.is_empty() {
            let share = left / groups.len() as f64;
            groups.retain(|&group| {
                let started = self.started.entry((need, group.into())).or_default();
                while *started + NOTHING < share {
                    // The most plentiful first.
                    let next = goods
                        .iter()
                        .filter(|good| good.group == group)
                        .filter_map(|good| Some((*self.items.get(&good.item)?, good)))
                        .filter(|(count, _)| *count > 0)
                        .max_by_key(|(count, good)| (*count, -good.item));
                    let Some((_, good)) = next else { break };
                    *self.items.entry(good.item).or_default() -= 1;
                    *self.used.entry(good.item).or_default() += 1;
                    *started += match self.stale.get_mut(&good.item) {
                        Some(stale) if *stale > 0 => {
                            *stale -= 1;
                            good.parts * stale_value(need)
                        }
                        _ => good.parts,
                    };
                }
                let taken = started.min(share);
                *started -= taken;
                left -= taken;
                if taken > NOTHING {
                    from.insert(group);
                }
                taken + NOTHING >= share
            });
        }
        (wanted - left.max(0.0), from.len())
    }
}
