use serde::{Deserialize, Serialize};

use super::settings::*;
use super::{Need, Stats, StressLevel};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trait {
    // Of birth.
    Brave,
    Lazy,
    Curious,
    Stubborn,
    Sociable,
    Solitary,
    Glutton,
    Sober,
    Patient,
    CarryingVoice,
    Hardy,
    Frail,
    Meticulous,
    Homesick,
    // Afflictions.
    Haunted,
    Melancholy,
    Wrath,
    Drunkenness,
    Insomnia,
    Distrust,
    Despair,
    Obsession,
    // Virtues.
    Hardened,
    Resolute,
    Inspired,
}

impl Trait {
    pub const OF_BIRTH: [Self; 14] = [
        Self::Brave,
        Self::Lazy,
        Self::Curious,
        Self::Stubborn,
        Self::Sociable,
        Self::Solitary,
        Self::Glutton,
        Self::Sober,
        Self::Patient,
        Self::CarryingVoice,
        Self::Hardy,
        Self::Frail,
        Self::Meticulous,
        Self::Homesick,
    ];
    pub const AFFLICTIONS: [Self; 8] = [
        Self::Haunted,
        Self::Melancholy,
        Self::Wrath,
        Self::Drunkenness,
        Self::Insomnia,
        Self::Distrust,
        Self::Despair,
        Self::Obsession,
    ];
    pub const VIRTUES: [Self; 3] = [Self::Hardened, Self::Resolute, Self::Inspired];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Brave => "brave",
            Self::Lazy => "lazy",
            Self::Curious => "curious",
            Self::Stubborn => "stubborn",
            Self::Sociable => "sociable",
            Self::Solitary => "solitary",
            Self::Glutton => "glutton",
            Self::Sober => "sober",
            Self::Patient => "patient",
            Self::CarryingVoice => "carrying_voice",
            Self::Hardy => "hardy",
            Self::Frail => "frail",
            Self::Meticulous => "meticulous",
            Self::Homesick => "homesick",
            Self::Haunted => "haunted",
            Self::Melancholy => "melancholy",
            Self::Wrath => "wrath",
            Self::Drunkenness => "drunkenness",
            Self::Insomnia => "insomnia",
            Self::Distrust => "distrust",
            Self::Despair => "despair",
            Self::Obsession => "obsession",
            Self::Hardened => "hardened",
            Self::Resolute => "resolute",
            Self::Inspired => "inspired",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::all().find(|one| one.slug() == slug)
    }

    pub fn all() -> impl Iterator<Item = Self> {
        Self::OF_BIRTH.into_iter().chain(Self::AFFLICTIONS).chain(Self::VIRTUES)
    }

    pub fn is_affliction(self) -> bool {
        Self::AFFLICTIONS.contains(&self)
    }

    /// Nobody is born with both.
    fn opposite(self) -> Option<Self> {
        Some(match self {
            Self::Sociable => Self::Solitary,
            Self::Solitary => Self::Sociable,
            Self::Glutton => Self::Sober,
            Self::Sober => Self::Glutton,
            Self::Hardy => Self::Frail,
            Self::Frail => Self::Hardy,
            _ => return None,
        })
    }
}

/// What the table `units.traits` says of a trait.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TraitRule {
    pub id: i16,
    pub kind: Trait,
    /// The need whose places cure it, for an affliction.
    pub cure: Option<Need>,
}

/// The traits of someone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Character(u32);

impl FromIterator<Trait> for Character {
    fn from_iter<T: IntoIterator<Item = Trait>>(traits: T) -> Self {
        Self(traits.into_iter().fold(0, |all, one| all | 1 << one as u32))
    }
}

impl Character {
    /// One or two traits, some of them those that the `parents` were born with. `random` gives a
    /// number from 0 to 1.
    pub fn at_birth(parents: &[Trait], mut random: impl FnMut() -> f64) -> Vec<Trait> {
        let mut traits: Vec<Trait> = Vec::new();
        let count = if random() < TWO_TRAITS { 2 } else { 1 };
        for _ in 0..count {
            let fits = |one: &Trait| {
                !traits.contains(one) && !traits.iter().any(|had| had.opposite() == Some(*one))
            };
            let mut from: Vec<Trait> = parents.iter().copied().filter(fits).collect();
            if from.is_empty() || random() >= INHERITED_TRAITS {
                from = Trait::OF_BIRTH.into_iter().filter(fits).collect();
            }
            traits.push(from[(random() * from.len() as f64) as usize]);
        }
        traits
    }

    pub fn has(self, one: Trait) -> bool {
        self.0 & 1 << one as u32 != 0
    }

    pub fn afflictions(self) -> usize {
        Trait::AFFLICTIONS.iter().filter(|one| self.has(**one)).count()
    }

    /// Among these, the traits they have.
    fn own<const N: usize>(self, values: [(Trait, f64); N]) -> impl Iterator<Item = (Trait, f64)> {
        values.into_iter().filter(move |(one, _)| self.has(*one))
    }

    /// The product of the factors of the traits they have.
    fn factor<const N: usize>(self, factors: [(Trait, f64); N]) -> f64 {
        self.own(factors).map(|(_, factor)| factor).product()
    }

    /// Factors of speed at work. `team`: whether others work with them.
    pub(super) fn speeds(self, team: bool) -> impl Iterator<Item = (Trait, f64)> {
        self.own([
            (Trait::Lazy, LAZY_SPEED),
            (Trait::Meticulous, METICULOUS_SPEED),
            (Trait::Drunkenness, DRUNK_SPEED),
            (Trait::Distrust, if team { DISTRUST_SPEED } else { 1.0 }),
        ])
    }

    pub fn work_speed(self, team: bool) -> f64 {
        self.speeds(team).map(|(_, factor)| factor).product()
    }

    /// Points of quality more.
    pub(crate) fn qualities(self) -> impl Iterator<Item = (Trait, f64)> {
        self.own([(Trait::Meticulous, METICULOUS_QUALITY), (Trait::Obsession, OBSESSED_QUALITY)])
    }

    pub fn quality(self) -> f64 {
        self.qualities().map(|(_, points)| points).sum()
    }

    /// `outside`: the skill is not one of their trade.
    pub fn learning(self, outside: bool) -> f64 {
        let always = self.factor([(Trait::Inspired, INSPIRED), (Trait::Despair, DESPAIR)]);
        if outside { always * self.factor([(Trait::Curious, CURIOUS)]) } else { always }
    }

    pub fn forgetting(self) -> f64 {
        self.factor([(Trait::Stubborn, STUBBORN)])
    }

    /// Parts of food eaten, for one of an ordinary person.
    pub fn appetite(self) -> f64 {
        self.factor([(Trait::Glutton, GLUTTON_PARTS), (Trait::Sober, SOBER_PARTS)])
    }

    /// Drinks taken, for one of an ordinary person.
    pub fn thirst(self) -> f64 {
        if self.has(Trait::Drunkenness) {
            DRUNK_DRINKS
        } else if self.has(Trait::Sober) {
            0.0
        } else {
            1.0
        }
    }

    /// Points of happiness, before what an empty belly allows. `kinds`: of food on the table.
    pub(super) fn moods(self, kinds: usize) -> impl Iterator<Item = (Trait, f64)> {
        let feast = if kinds >= VARIED_TABLE { FEAST } else { 0.0 };
        self.own([(Trait::Glutton, feast), (Trait::Melancholy, -GLOOM)])
    }

    pub fn happiness(self, kinds: usize) -> f64 {
        self.moods(kinds).map(|(_, points)| points).sum()
    }

    /// Whether the obsessed go on working when they should rest.
    pub fn refuses_rest(self, random: f64) -> bool {
        self.has(Trait::Obsession) && random < OBSESSED_REFUSAL
    }

    pub fn tiring(self) -> f64 {
        self.factor([(Trait::Lazy, LAZY_TIRING)])
    }
}

/// What a trait can change. In percent, more or less than an ordinary person, unless it says
/// otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Speed,
    TeamSpeed,
    /// In points.
    Quality,
    Learning,
    OutsideLearning,
    /// The speed of those they teach.
    Pupils,
    Forgetting,
    Food,
    Drinks,
    /// In points.
    Happiness,
    /// In points.
    VariedTable,
    /// Leisure, when they work with others.
    Company,
    Tiring,
    Recovery,
    RestAlone,
    RestInCrowd,
    Stress,
    StressAway,
    /// Of those on the same cell.
    StressAround,
    /// Chance of going on working when they should rest.
    RefusesRest,
    /// Obeys when others would refuse. No number.
    NeverRefuses,
}

impl Trait {
    /// What it changes, measured on the rules themselves. Empty when the game has no rule for it.
    pub fn effects(self) -> Vec<(Effect, f64)> {
        let one = Character::from_iter([self]);
        let among = |others, away| Surroundings { character: one, others, away, ..Surroundings::default() };
        let percent = |factor: f64| ((factor - 1.0) * 100.0).round();
        // The second one is told only when it differs from the first, or adds to it.
        let speed = one.work_speed(false);
        let learning = one.learning(false);
        let recovery = among(1, false).recovery();
        let mood = one.happiness(0);
        let stress = among(1, false).burden();
        let only = |kind: Trait, value: f64| if self == kind { value } else { 0.0 };
        let mut effects = vec![
            (Effect::Speed, percent(speed)),
            (Effect::TeamSpeed, percent(one.work_speed(true) / speed)),
            (Effect::Quality, one.quality()),
            (Effect::Learning, percent(learning)),
            (Effect::OutsideLearning, percent(one.learning(true) / learning)),
            (Effect::Pupils, only(Self::Patient, percent(PATIENT))),
            (Effect::Forgetting, percent(one.forgetting())),
            (Effect::Food, percent(one.appetite())),
            (Effect::Drinks, percent(one.thirst())),
            (Effect::Happiness, mood),
            (Effect::VariedTable, one.happiness(VARIED_TABLE) - mood),
            (Effect::Company, only(Self::Sociable, A_FACE * 100.0)),
            (Effect::Tiring, percent(one.tiring())),
            (Effect::Recovery, percent(recovery)),
            (Effect::RestAlone, percent(among(0, false).recovery() / recovery)),
            (Effect::RestInCrowd, percent(among(CROWD, false).recovery() / recovery)),
            (Effect::Stress, percent(stress)),
            (Effect::StressAway, percent(among(1, true).burden() / stress)),
            (Effect::StressAround, only(Self::Wrath, percent(WRATH_AROUND))),
            (Effect::RefusesRest, only(Self::Obsession, (OBSESSED_REFUSAL * 100.0).round())),
        ];
        effects.retain(|(_, value)| *value != 0.0);
        if StressLevel::Worn.refusal(one) < StressLevel::Worn.refusal(Character::default()) {
            effects.push((Effect::NeverRefuses, 0.0));
        }
        effects
    }
}

/// What surrounds someone, for their fatigue and their stress.
#[derive(Debug, Clone, Copy, Default)]
pub struct Surroundings {
    pub character: Character,
    /// A tavern, a temple or baths are at hand.
    pub soothed: bool,
    /// How many others are on the cell.
    pub others: i32,
    /// One of them is full of wrath.
    pub wrath: bool,
    /// Out of their domain.
    pub away: bool,
}

impl Surroundings {
    /// How much faster they recover from everything.
    pub(super) fn rests(&self) -> impl Iterator<Item = (Trait, f64)> {
        let company = match self.others {
            0 => ALONE_REST,
            others if others >= CROWD => CROWDED_REST,
            _ => 1.0,
        };
        self.character.own([(Trait::Solitary, company), (Trait::Insomnia, INSOMNIA)])
    }

    pub(super) fn rest(&self) -> f64 {
        self.rests().map(|(_, factor)| factor).product()
    }

    /// How much faster stress falls near a tavern, a temple or baths.
    pub(super) fn places(&self) -> f64 {
        if self.soothed { SOOTHING } else { 1.0 }
    }

    pub(super) fn recovery(&self) -> f64 {
        self.rest() * self.character.factor([(Trait::Hardy, HARDY)])
    }

    /// How much of the stress they receive.
    pub(super) fn burdens(&self) -> impl Iterator<Item = (Trait, f64)> {
        let homesick = if self.away { HOMESICK } else { 1.0 };
        self.character.own([(Trait::Hardened, HARDENED), (Trait::Homesick, homesick)])
    }

    pub(super) fn wrath_burden(&self) -> f64 {
        if self.wrath { WRATH_AROUND } else { 1.0 }
    }

    pub(super) fn burden(&self) -> f64 {
        self.burdens().map(|(_, factor)| factor).product::<f64>() * self.wrath_burden()
    }
}

// ---------- The crisis ----------

/// Chance of breaking down after so many days at 80 of stress or more.
pub fn breaking(now: &Stats, days: f64) -> f64 {
    let a_day = BREAKING * (1.5 - f64::from(now.will) / 20.0);
    1.0 - (1.0 - a_day).powf(days)
}

/// Share of the crises that give a virtue instead of an affliction.
pub fn virtue_share(now: &Stats) -> f64 {
    VIRTUE.0 + VIRTUE.1 * f64::from(now.will)
}

/// What brought someone to break down, besides too much work.
#[derive(Debug, Clone, Copy, Default)]
pub struct Causes {
    pub hungry_or_cold: bool,
    pub long_misery: bool,
    pub same_task: bool,
    /// Someone close died lately.
    pub grief: bool,
}

/// The mark that a crisis leaves. Nothing for someone who already has all they can bear.
pub fn mark_of_crisis(
    now: &Stats,
    character: Character,
    causes: Causes,
    mut random: impl FnMut() -> f64,
) -> Option<Trait> {
    if character.afflictions() >= MOST_AFFLICTIONS {
        return None;
    }
    let missing = |among: &[Trait]| -> Vec<Trait> {
        among.iter().copied().filter(|one| !character.has(*one)).collect()
    };
    let virtues = missing(&Trait::VIRTUES);
    let marks = if random() < virtue_share(now) && !virtues.is_empty() {
        virtues
    } else {
        let mut possible = vec![Trait::Wrath, Trait::Drunkenness];
        if causes.hungry_or_cold {
            possible.push(Trait::Despair);
        }
        if causes.long_misery || causes.grief {
            possible.push(Trait::Melancholy);
        }
        if causes.same_task {
            possible.push(Trait::Obsession);
        }
        missing(&possible)
    };
    // With one affliction at most, one of the first two is always left.
    marks.get((random() * marks.len() as f64) as usize).copied()
}

/// Days to cure an affliction. `place`: what the domain offers for it, from 0 to 1; without a
/// place nothing heals. `healer`: level of the most skilled.
pub fn cure_days(place: f64, healer: f64) -> Option<f64> {
    let (longest, shortest) = CURE_DAYS;
    let skill = (healer / GREAT_HEALER).clamp(0.0, 1.0);
    (place > 0.0).then_some(longest - (longest - shortest) * skill)
}
