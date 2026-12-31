//! Couples, births and deaths. Ages and lengths of time are in years of life.

use super::settings::*;

/// Someone of a domain, as families see them.
#[derive(Debug, Clone, Default)]
pub struct Relative {
    pub id: i64,
    pub age: f64,
    pub man: bool,
    pub lord: bool,
    pub father: Option<i64>,
    pub mother: Option<i64>,
    pub partner: Option<i64>,
    /// Since the death of their partner.
    pub widowed: Option<f64>,
    pub happiness: f64,
}

impl Relative {
    pub fn grown(&self) -> bool {
        self.age >= ADULT_AGE
    }

    /// Whether they may meet someone.
    fn free(&self) -> bool {
        let mourns = self.widowed.is_some_and(|years| years < MOURNING_YEARS);
        !self.lord
            && !mourns
            && (self.partner.is_none() || self.widowed.is_some())
            && (COUPLE_AGES.0..=COUPLE_AGES.1).contains(&self.age)
            && self.happiness >= CONTENT
    }

    fn close_kin(&self, other: &Self) -> bool {
        let child_of = |child: &Self, parent: &Self| {
            [child.father, child.mother].contains(&Some(parent.id))
        };
        let shared = |a: Option<i64>, b: Option<i64>| a.is_some() && a == b;
        child_of(self, other)
            || child_of(other, self)
            || shared(self.father, other.father)
            || shared(self.mother, other.mother)
    }

    /// Whether a man and a woman of the same domain may become a couple.
    pub fn suits(&self, other: &Self) -> bool {
        self.man != other.man
            && self.free()
            && other.free()
            && (self.age - other.age).abs() <= COUPLE_GAP
            && !self.close_kin(other)
    }

    /// Whether a mother and her partner may have a child. `ages`: those of the children they had
    /// together; `ration`: the share of what people want to eat that they get.
    pub fn may_bear(&self, father: &Self, ages: &[f64], ration: f64) -> bool {
        !self.man
            && self.widowed.is_none()
            && self.partner == Some(father.id)
            && (MOTHER_AGES.0..=MOTHER_AGES.1).contains(&self.age)
            && self.happiness >= CONTENT
            && father.happiness >= CONTENT
            && ration >= HUNGRY
            && ages.len() < MOST_CHILDREN
            && ages.iter().all(|age| *age >= YEARS_BETWEEN_BIRTHS)
    }
}

/// Chance of a natural death in a year, at this age.
pub fn dying(age: f64) -> f64 {
    if age < DEATH_FROM { 0.0 } else { (DEATH_BASE * DEATH_RISE.powf(age - DEATH_FROM)).min(1.0) }
}

/// The chance within `years` of what has this `chance` in one year.
pub fn within(years: f64, chance: f64) -> f64 {
    1.0 - (1.0 - chance).powf(years)
}

/// How many people with a name such a population gives.
pub fn notables_of(population: i32) -> i32 {
    population / PEOPLE_PER_NOTABLE
}

/// How many more children a domain may have: `known` people with a name, children too. Newcomers
/// leave these beds free, or a full domain would never see a birth.
pub fn children_to_come(population: i32, known: i32) -> i32 {
    let most = (ROOM_FOR_FAMILIES * f64::from(notables_of(population))).ceil() as i32;
    (most - known).max(0)
}

pub fn room_for_a_child(population: i32, known: i32, beds: i32) -> bool {
    population < beds && children_to_come(population, known) > 0
}

/// Whether the player should hear, between these two ages, that a master has nobody to follow.
pub fn worth_a_warning(before: f64, now: f64) -> bool {
    HEIRLESS_AGES.iter().any(|age| before < *age && now >= *age)
}
