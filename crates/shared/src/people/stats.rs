use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::settings::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stat {
    Vigor,
    Dexterity,
    Perception,
    Mind,
    Will,
    Presence,
}

impl Stat {
    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "vigor" => Self::Vigor,
            "dexterity" => Self::Dexterity,
            "perception" => Self::Perception,
            "mind" => Self::Mind,
            "will" => Self::Will,
            "presence" => Self::Presence,
            _ => return None,
        })
    }
}

/// The six statistics, from 4 to 18.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
pub struct Stats {
    pub vigor: i32,
    pub dexterity: i32,
    pub perception: i32,
    pub mind: i32,
    pub will: i32,
    pub presence: i32,
}

impl Stats {
    pub fn all(value: i32) -> Self {
        Self {
            vigor: value,
            dexterity: value,
            perception: value,
            mind: value,
            will: value,
            presence: value,
        }
    }

    /// The lottery of birth: 11 on average. `random` gives a number from 0 to 1.
    pub fn at_birth(mut random: impl FnMut() -> f64) -> Self {
        let mut draw = || 4 + (random() * 8.0) as i32 + (random() * 8.0) as i32;
        Self {
            vigor: draw(),
            dexterity: draw(),
            perception: draw(),
            mind: draw(),
            will: draw(),
            presence: draw(),
        }
    }

    /// A child falls between the two parents, two points more or less.
    pub fn inherited(a: &Self, b: &Self, mut random: impl FnMut() -> f64) -> Self {
        let mut draw = |a: i32, b: i32| {
            let between = f64::from(a.min(b)) + random() * f64::from((a - b).abs());
            let beyond = (random() * 2.0 - 1.0) * INHERITED_SPREAD;
            (between + beyond).round_ties_even().clamp(4.0, 18.0) as i32
        };
        Self {
            vigor: draw(a.vigor, b.vigor),
            dexterity: draw(a.dexterity, b.dexterity),
            perception: draw(a.perception, b.perception),
            mind: draw(a.mind, b.mind),
            will: draw(a.will, b.will),
            presence: draw(a.presence, b.presence),
        }
    }

    pub fn get(&self, stat: Stat) -> i32 {
        match stat {
            Stat::Vigor => self.vigor,
            Stat::Dexterity => self.dexterity,
            Stat::Perception => self.perception,
            Stat::Mind => self.mind,
            Stat::Will => self.will,
            Stat::Presence => self.presence,
        }
    }

    /// Vigor and dexterity decline with age, the mind gains a point. The rest does not move.
    pub fn at_age(&self, age: f64) -> Self {
        let declined = |value: i32, (from, every): (f64, f64)| {
            (value - (((age - from) / every) as i32).max(0)).max(4)
        };
        Self {
            vigor: declined(self.vigor, VIGOR_DECLINE),
            dexterity: declined(self.dexterity, DEXTERITY_DECLINE),
            mind: if age >= WISE_AGE { (self.mind + 1).min(18) } else { self.mind },
            ..*self
        }
    }
}

/// What life alone teaches: from 1 to 20.
pub fn global_level(age: f64) -> f64 {
    ((age - ADULT_AGE) / YEARS_PER_GLOBAL_LEVEL).clamp(1.0, TOP_LEVEL)
}
