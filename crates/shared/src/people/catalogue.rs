use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{Good, NeedRule, Stat, Trait, TraitRule};
use super::settings::*;

/// A skill, or a basic gesture when it has no family. The table `units.skills` says which exist.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub id: i16,
    pub slug: String,
    pub family: Option<i16>,
    /// Two or three, the one that counts most first.
    pub stats: Vec<Stat>,
    /// The basic gesture it starts from.
    pub base: Option<i16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Link {
    Strong,
    Medium,
    Weak,
}

impl Link {
    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "strong" => Self::Strong,
            "medium" => Self::Medium,
            "weak" => Self::Weak,
            _ => return None,
        })
    }

    pub fn share(self) -> f64 {
        match self {
            Self::Strong => STRONG_LINK,
            Self::Medium => MEDIUM_LINK,
            Self::Weak => WEAK_LINK,
        }
    }
}

/// The skills of a trade.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trade {
    pub main: Option<i16>,
    pub second: Option<i16>,
}

/// The skills, their links and the trades, as the database gives them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalogue {
    pub skills: HashMap<i16, Skill>,
    links: HashMap<i16, Vec<(i16, Link)>>,
    /// By number of the profession.
    pub trades: HashMap<i16, Trade>,
    pub needs: Vec<NeedRule>,
    pub goods: Vec<Good>,
    pub traits: Vec<TraitRule>,
}

impl Catalogue {
    pub fn new(
        skills: impl IntoIterator<Item = Skill>,
        links: impl IntoIterator<Item = (i16, i16, Link)>,
        trades: impl IntoIterator<Item = (i16, Trade)>,
    ) -> Self {
        let mut both_ways: HashMap<i16, Vec<(i16, Link)>> = HashMap::new();
        for (a, b, link) in links {
            both_ways.entry(a).or_default().push((b, link));
            both_ways.entry(b).or_default().push((a, link));
        }
        Self {
            skills: skills.into_iter().map(|skill| (skill.id, skill)).collect(),
            links: both_ways,
            trades: trades.into_iter().collect(),
            ..Self::default()
        }
    }

    pub fn links(&self, skill: i16) -> &[(i16, Link)] {
        self.links.get(&skill).map_or(&[], Vec::as_slice)
    }

    pub fn trade(&self, profession: i16) -> Trade {
        self.trades.get(&profession).copied().unwrap_or_default()
    }

    pub fn trait_rule(&self, kind: Trait) -> Option<&TraitRule> {
        self.traits.iter().find(|rule| rule.kind == kind)
    }

    pub fn by_slug(&self, slug: &str) -> Option<&Skill> {
        self.skills.values().find(|skill| skill.slug == slug)
    }

    pub fn basics(&self) -> impl Iterator<Item = &Skill> {
        self.skills.values().filter(|skill| skill.family.is_none())
    }
}
