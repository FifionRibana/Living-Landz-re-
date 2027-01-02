//! The rank of a domain: what the next one asks for, and when it rises or falls. Nothing that was
//! built is ever taken away.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{Rank, TERRITORY};
use crate::{BuildingTypeEnum, OrganizationType};

/// Something a rank asks for.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Condition {
    pub what: Asked,
    pub has: u32,
    pub needs: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    People,
    Building(BuildingTypeEnum),
    /// Different ones.
    Workshops,
}

impl Condition {
    pub fn is_met(&self) -> bool {
        self.has >= self.needs
    }
}

impl Rank {
    /// From the smallest to the largest.
    pub const ALL: [Self; 5] = [Self::Hamlet, Self::Village, Self::Borough, Self::Town, Self::City];

    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self as usize + 1).copied()
    }

    fn before(self) -> Option<Self> {
        Self::ALL.get((self as usize).checked_sub(1)?).copied()
    }

    /// « Village ».
    pub fn name(self) -> &'static str {
        &self.rule().name_fr
    }

    fn rule(self) -> &'static super::RankRule {
        TERRITORY.ranks.iter().find(|one| one.slug == self).expect("checked when read")
    }

    /// The one of a domain, as the database has it. What is above a city has its rights.
    pub fn of(domain: OrganizationType) -> Self {
        match domain {
            OrganizationType::Hamlet => Self::Hamlet,
            OrganizationType::Village => Self::Village,
            OrganizationType::Town => Self::Borough,
            OrganizationType::City => Self::Town,
            _ => Self::City,
        }
    }

    pub fn organization(self) -> OrganizationType {
        match self {
            Self::Hamlet => OrganizationType::Hamlet,
            Self::Village => OrganizationType::Village,
            Self::Borough => OrganizationType::Town,
            Self::Town => OrganizationType::City,
            Self::City => OrganizationType::Metropolis,
        }
    }
}

/// All that a rank asks for, whether it is there or not. `built`: what stands in the domain.
pub fn conditions(rank: Rank, people: u32, built: &HashSet<BuildingTypeEnum>) -> Vec<Condition> {
    let rule = rank.rule();
    let workshops = built.intersection(&TERRITORY.workshops).count() as u32;
    let buildings = rule.needs.iter().map(|kind| Condition {
        what: Asked::Building(*kind),
        has: u32::from(built.contains(kind)),
        needs: 1,
    });
    let mut all = vec![Condition { what: Asked::People, has: people, needs: rule.people }];
    all.extend(buildings);
    if rule.workshops > 0 {
        all.push(Condition { what: Asked::Workshops, has: workshops, needs: rule.workshops });
    }
    all
}

/// Where a domain is between two ranks. Times are in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Climb {
    pub rank: Rank,
    /// Since when it has all that the next rank asks for.
    pub ready_since: Option<f64>,
    /// Since when it has too few people for its own.
    pub short_since: Option<f64>,
}

impl Climb {
    /// Looks at the domain as it is now. `day`: how long one lasts, in seconds.
    pub fn pass(&mut self, now: f64, day: f64, people: u32, built: &HashSet<BuildingTypeEnum>) {
        let ready = self.rank.next().is_some_and(|next| conditions(next, people, built).iter().all(Condition::is_met));
        self.ready_since = ready.then(|| self.ready_since.unwrap_or(now));
        let least = f64::from(self.rank.rule().people) * TERRITORY.promotion.fall_below;
        self.short_since = (f64::from(people) < least).then(|| self.short_since.unwrap_or(now));
        let to = if self.rises_at(day).is_some_and(|at| at <= now) {
            self.rank.next()
        } else if self.falls_at(day).is_some_and(|at| at <= now) {
            self.rank.before()
        } else {
            None
        };
        if let Some(rank) = to {
            *self = Self { rank, ready_since: None, short_since: None };
        }
    }

    pub fn rises_at(&self, day: f64) -> Option<f64> {
        Some(self.ready_since? + TERRITORY.promotion.automatic_after_days * day)
    }

    pub fn falls_at(&self, day: f64) -> Option<f64> {
        Some(self.short_since? + TERRITORY.promotion.grace_days * day)
    }
}

/// The one that a building asks for.
pub fn rank_for(kind: BuildingTypeEnum) -> Rank {
    TERRITORY.buildings.get(&kind).map_or(Rank::Hamlet, |needs| needs.rank)
}
