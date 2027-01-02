//! What the wild animals do to people: what they steal and eat, and what happens when they meet.

use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::settings::{FENCE_STOPS, ORDINARY_RESPITE_DAYS, WOLF};
use super::{Ground, Moment, Species, Temper, WILDLIFE};
use crate::BuildingTypeEnum;
use crate::grid::GridCell;

/// How the animals of a building are kept, from the worst to the best against the wolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Guard {
    OpenFlock,
    Fence,
    /// Nobody trains dogs yet.
    Dog,
    Shepherd,
    ShepherdAndDog,
    /// Indoors for the night.
    Shed,
}

impl Guard {
    /// The best of what protects a place.
    pub fn of(fenced: bool, shepherd: bool, indoors: bool) -> Self {
        match () {
            _ if indoors => Self::Shed,
            _ if shepherd => Self::Shepherd,
            _ if fenced => Self::Fence,
            _ => Self::OpenFlock,
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::OpenFlock => "open_flock",
            Self::Fence => "fence",
            Self::Dog => "dog",
            Self::Shepherd => "shepherd",
            Self::ShepherdAndDog => "shepherd_and_dog",
            Self::Shed => "shed",
        }
    }

    /// How long those it drove back stay away.
    pub fn respite_days(self) -> f64 {
        WILDLIFE.repelled_days.get(self.slug()).copied().unwrap_or(ORDINARY_RESPITE_DAYS)
    }
}

/// The animals that a building holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode, Serialize, Deserialize)]
pub enum Flock {
    Sheep,
    Hens,
    Hives,
}

impl Flock {
    pub fn of(building: BuildingTypeEnum) -> Option<Self> {
        match building {
            BuildingTypeEnum::Bergerie => Some(Self::Sheep),
            BuildingTypeEnum::Poulailler => Some(Self::Hens),
            BuildingTypeEnum::Rucher => Some(Self::Hives),
            _ => None,
        }
    }

    /// How many a new building holds. Nothing is born there yet.
    pub fn full(self) -> u16 {
        match self {
            Self::Sheep => 40,
            Self::Hens => 20,
            Self::Hives => 10,
        }
    }

    pub fn ground(self) -> Ground {
        match self {
            Self::Sheep => Ground::Pasture,
            Self::Hens => Ground::Coop,
            Self::Hives => Ground::Hives,
        }
    }

    /// Who comes for it first.
    pub fn enemy(self) -> &'static str {
        match self {
            Self::Sheep => WOLF,
            Self::Hens => "fox",
            Self::Hives => "bear",
        }
    }

    /// The wolves come for the sheep, the fox for the hens, the bear for the hives or a sheep.
    pub fn is_raided_by(self, slug: &str) -> bool {
        slug == self.enemy() || (self, slug) == (Self::Sheep, "bear")
    }

    /// The chance that an attack succeeds. Nothing protects the hives.
    pub fn risk(self, slug: &str, guard: Guard) -> f64 {
        chance_on(slug, if self == Self::Hives { "hives" } else { guard.slug() })
    }

    /// An attack: how many animals it takes. `draw` gives numbers from 0 to 1.
    pub fn attacked(self, slug: &str, guard: Guard, draw: impl FnMut() -> f64) -> u16 {
        taken(slug, self.risk(slug, guard), draw)
    }

    /// For how many days those driven back stay away.
    pub fn respite_days(self, guard: Guard) -> f64 {
        if self == Self::Hives { ORDINARY_RESPITE_DAYS } else { guard.respite_days() }
    }
}

/// The flock of a building, as its owner knows it.
#[derive(Debug, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct FlockView {
    pub cell: GridCell,
    pub kind: Flock,
    /// How many are left.
    pub count: u16,
    pub fenced: bool,
    /// Someone of the domain is there.
    pub shepherd: bool,
    /// The player wants them indoors at night. It takes someone there.
    pub indoors: bool,
    /// The player has been away for days: the domain brings them in by itself.
    pub alone: bool,
    /// The last one of these days.
    pub raid: Option<Raid>,
}

/// A night when wild animals came, whatever the number of attacks.
#[derive(Debug, Clone, Copy, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct Raid {
    pub species: i16,
    /// What stood in their way.
    pub guard: Guard,
    pub taken: u16,
    /// In seconds since 1970.
    pub at: f64,
}

impl Raid {
    /// The day when its night began: noon is between two nights.
    pub fn night(&self) -> i64 {
        ((self.at - 43_200.0) / 86_400.0).floor() as i64
    }
}

impl FlockView {
    /// What protects it now.
    pub fn guard(&self, night: bool) -> Guard {
        Guard::of(self.fenced, self.shepherd, night && (self.alone || self.indoors && self.shepherd))
    }

    /// An attack, where it stands now: what is taken is gone.
    pub fn attacked(&mut self, species: &Species, moment: &Moment, draw: impl FnMut() -> f64) -> Raid {
        let guard = self.guard(moment.is_night());
        let taken = self.kind.attacked(&species.slug, guard, draw).min(self.count);
        self.count -= taken;
        let raid = Raid { species: species.id, guard, taken, at: moment.now };
        let before = self.raid.filter(|before| before.night() == raid.night()).map_or(0, |before| before.taken);
        self.raid = Some(Raid { taken: before + taken, ..raid });
        raid
    }
}

/// A bear feeds in the orchards: nobody has said what it costs.
pub fn feeds_in_orchards(slug: &str, mut draw: impl FnMut() -> f64) -> bool {
    draw() < chance_on(slug, "orchard")
}

fn chance_on(slug: &str, target: &str) -> f64 {
    WILDLIFE.attack.get(slug).and_then(|attack| attack.get(target)).copied().unwrap_or(0.0)
}

fn taken(slug: &str, risk: f64, mut draw: impl FnMut() -> f64) -> u16 {
    if draw() >= risk {
        return 0;
    }
    let [least, most] = WILDLIFE.taken.get(slug).copied().unwrap_or([1, 1]);
    least + (draw() * f64::from(most - least + 1)) as u16
}

/// Whether a fence keeps them out of a field.
pub fn is_fenced_out(slug: &str) -> bool {
    FENCE_STOPS.contains(&slug)
}

/// The part of the harvest of a cell that a herd eats in a night.
pub fn damage(slug: &str, count: u16, ground: Ground) -> f64 {
    let name = match ground {
        Ground::GreenField => "field_green",
        Ground::RipeField => "field_ripe",
        Ground::Orchard => "orchard",
        Ground::YoungOrchard => "orchard_young",
        _ => return 0.0,
    };
    let eaten = WILDLIFE.damage.get(slug).and_then(|damage| damage.get(name)).copied().unwrap_or(0.0);
    (eaten * (f64::from(count) / 6.0).powf(0.6)).min(0.6)
}

/// What happens when people meet a herd. Nobody is hurt: once there is combat, this will decide
/// whether it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
pub enum Meeting {
    TheyLeave,
    TheyKeepAway,
    /// People step back.
    ItStandsUp,
    /// People go home.
    TheyFollow,
    ItRunsOff,
}

impl Meeting {
    pub fn stops_work(self) -> bool {
        matches!(self, Self::ItStandsUp | Self::TheyFollow)
    }
}

/// People meet a herd: what happens, and the stress for each of them. `bold`: see
/// [`is_bold`](super::is_bold).
pub fn meet(species: &Species, bold: bool, people: u32, torch: bool, night: bool) -> (Meeting, f64) {
    let temper = species.params.temper;
    let settings = &WILDLIFE.people;
    if matches!(temper, Temper::Shy | Temper::Stubborn) {
        return (Meeting::TheyLeave, 0.0);
    }
    if people >= settings.safe_group || torch {
        return (Meeting::TheyKeepAway, 2.0);
    }
    if !bold && temper != Temper::Bold {
        return (Meeting::TheyLeave, 2.0);
    }
    let frightens = matches!(species.slug.as_str(), WOLF | "bear");
    let stress = if night { settings.lone_night_stress } else { settings.lone_day_stress };
    let meeting = match temper {
        Temper::Bold => Meeting::ItStandsUp,
        _ if species.slug == WOLF => Meeting::TheyFollow,
        _ => Meeting::ItRunsOff,
    };
    (meeting, if frightens { stress } else { 0.0 })
}

/// Whether people hunt it: all those that do not hunt.
pub fn is_game(species: &Species) -> bool {
    !WILDLIFE.hunger_per_day.contains_key(&species.slug)
}
