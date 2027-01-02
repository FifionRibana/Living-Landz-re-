//! How people are, and what they would do of an order. Times are real seconds, the factor of the
//! development mode included.

use serde::{Deserialize, Serialize};

use super::combat::{Stance, WoundState};
use crate::combat::Severity;
use crate::goods::Pace;
use crate::people::{Explained, Need, Stats, Trait};
use crate::{ProfessionEnum, ResourceSpecificTypeEnum, TerrainChunkId, grid::GridCell};

/// Client asks how these people are, or everyone of theirs when it names nobody.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RequestPeopleMsg {
    pub unit_ids: Vec<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PeopleMsg {
    pub people: Vec<PersonState>,
    /// With everyone only, and once the player has a domain.
    pub domain: Option<DomainState>,
    /// With everyone only: the people of the player, children too, and their dead.
    pub families: Vec<Kin>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PersonState {
    pub unit_id: u64,
    pub age: f64,
    /// At their age.
    pub stats: Stats,
    pub skills: Vec<SkillState>,
    pub traits: Vec<Trait>,
    /// From 0 to 1; empty out of a domain. A need that does not count now is not there.
    pub needs: Vec<(Need, f64)>,
    /// The expected ones that lack something, the worst first.
    pub lacks: Vec<Need>,
    pub happiness: Explained,
    /// Where happiness goes, when a domain leads it somewhere.
    pub aimed: Option<f64>,
    /// The causes are points a day, at work or at rest.
    pub stress: Explained,
    pub works: bool,
    pub fatigue: f64,
    pub resting: bool,
    /// 100 for a craftsman of level 7 in good shape, in the skill that follows.
    pub speed: Explained,
    pub at_skill: i16,
    pub wound: Option<WoundState>,
    pub stance: Stance,
    /// The last events, the most recent first.
    pub story: Vec<Memory>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SkillState {
    pub skill: i16,
    /// The one that counts at work.
    pub level: f32,
    pub cap: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Memory {
    /// Seconds since 1970.
    pub at: u64,
    pub event: LifeEvent,
}

/// What someone remembers. The others are named, for they may be gone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum LifeEvent {
    Arrival,
    Trade(ProfessionEnum),
    /// Quality from 0 to 100.
    Masterpiece { item: i32, quality: f64 },
    /// An affliction or a virtue.
    Crisis(Trait),
    Cured(Trait),
    /// In the domain, to parents who live there.
    Birth,
    /// They come of age.
    Grown,
    Couple(String),
    /// They have a child.
    Child(String),
    /// Someone close died.
    Grief(String),
    /// Against wild animals: which, how many, and what it cost.
    Fight { foe: String, count: u16, won: bool, wound: Severity },
    /// Of honour, against another lord.
    Duel { rival: String, won: bool, wound: Severity },
    /// In a group, against the people of someone.
    Battle { against: String, won: bool, wound: Severity },
}

/// Someone in a family: alive or dead, child or grown-up.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Kin {
    pub id: u64,
    pub first_name: String,
    pub last_name: String,
    pub avatar_url: Option<String>,
    /// Now, or at their death.
    pub age: f64,
    pub dead: bool,
    pub father: Option<u64>,
    pub mother: Option<u64>,
    pub partner: Option<u64>,
    /// At birth.
    pub stats: Stats,
    /// Those of birth, and the parent each one comes from.
    pub traits: Vec<(Trait, Option<u64>)>,
}

/// What the people of a domain live on.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DomainState {
    pub people: i32,
    pub beds: u32,
    pub needs: Vec<NeedState>,
    /// Real seconds before there is nothing left to eat, the grain still to bake included.
    pub reserves: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NeedState {
    pub need: Need,
    /// Whether the rank of the domain makes people expect it.
    pub expected: bool,
    /// Parts used each day by everyone; 0 when it uses nothing.
    pub daily: f64,
    /// The items it comes from, and how many a day.
    pub items: Vec<(i32, f64)>,
    pub lasts: Option<u64>,
    /// On average, from 0 to 1. Nothing when it does not count now.
    pub satisfaction: Option<f64>,
    /// Points of happiness won or lost.
    pub happiness: f64,
}

/// A work that people can be asked to do.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum WorkOrder {
    /// `least`: quality asked of the materials.
    Craft { recipe: i32, quantity: u32, pace: Pace, least: f64 },
    Harvest(ResourceSpecificTypeEnum),
    Train(ProfessionEnum),
    /// What the fields of the farm on the cell ask for, one after the other.
    Tend,
    /// Rounds along the parcels of the domain that ask for it. Wherever they are.
    Guard,
}

/// Client asks what everyone on a cell would do of an order.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RequestForecastMsg {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub order: WorkOrder,
    /// Those the player thinks of sending.
    pub unit_ids: Vec<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ForecastMsg {
    /// What was asked.
    pub asked: RequestForecastMsg,
    /// Alone, for each one of the player's people on the cell.
    pub each: Vec<Outcome>,
    /// All those asked for, together.
    pub together: Option<Together>,
    pub lesson: Option<Lesson>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Outcome {
    pub unit_id: u64,
    pub level: f64,
    /// The level is high enough.
    pub able: bool,
    pub seconds: u64,
    pub speed: Explained,
    pub quality: Option<Explained>,
    /// They would stop to rest first.
    pub tired: bool,
    /// Chance of refusing, if they are asked to work without rest.
    pub refusal: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Together {
    pub seconds: u64,
    pub quality: Option<Explained>,
    /// The worst and the best quality that chance can give.
    pub range: Option<(f64, f64)>,
    /// Chance that one of them at least refuses.
    pub refusal: f64,
}

/// What learning a trade takes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Lesson {
    pub level: f64,
    pub cap: f64,
    /// Name and presence of the one who would teach.
    pub master: Option<(String, i32)>,
    pub taught: Option<Steps>,
    pub alone: Steps,
}

/// Seconds until they are a companion, then a master. Nothing when it is out of reach.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    pub companion: Option<u64>,
    pub master: Option<u64>,
}
