use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::Expansion;
use crate::BuildingTypeEnum;

const FILE: &str = include_str!("../../../../tools/game_seed/data/territoire.json");

/// The settings of the domains, from `territoire.json`. None of their numbers may lie about
/// elsewhere.
pub static TERRITORY: LazyLock<Territory> = LazyLock::new(|| read(FILE).expect("territoire.json"));

pub struct Territory {
    pub placement: Placement,
    pub parcels: Cut,
    pub expansion: Expansion,
    pub ranks: Vec<RankRule>,
    pub(super) promotion: Promotion,
    /// Those that a rank counts.
    pub(super) workshops: HashSet<BuildingTypeEnum>,
    pub buildings: HashMap<BuildingTypeEnum, Needs>,
    pub(super) refusals: HashMap<String, String>,
    pub(super) ground: HashMap<Ground, String>,
}

#[derive(Debug, Deserialize)]
pub struct Placement {
    /// How many cells from a street a dwelling may be, through other dwellings: 1 beside it.
    pub dwelling_depth: u32,
    /// The same for a field, through other fields.
    pub field_depth: u32,
    pub isolated: Isolated,
    pub distance: Distance,
}

/// How the land is cut in parcels, in cells. The `world_seed` beside these two is the one of the
/// reference: the real one is a secret of the database, that only the server reads.
#[derive(Debug, Deserialize)]
pub struct Cut {
    /// Between two seeds before the jitter.
    pub spacing: i32,
    /// The largest move of a seed, on each axis.
    pub jitter: i32,
}

/// What becomes of a building that no street reaches.
#[derive(Debug, Deserialize)]
pub struct Isolated {
    /// The part of the usual speed that people work at there.
    pub work: f64,
}

/// What the way to the market costs a work, in part of its time.
#[derive(Debug, Deserialize)]
pub struct Distance {
    pub per_cell: f64,
    pub street_factor: StreetFactor,
    pub green_up_to: f64,
    pub yellow_up_to: f64,
}

#[derive(Debug, Deserialize)]
pub struct StreetFactor {
    pub dirt: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rank {
    Hamlet,
    Village,
    Borough,
    Town,
    City,
}

/// What it takes to have a rank.
#[derive(Debug)]
pub struct RankRule {
    pub slug: Rank,
    pub name_fr: String,
    pub(super) people: u32,
    pub(super) needs: Vec<BuildingTypeEnum>,
    /// How many different ones.
    pub(super) workshops: u32,
}

#[derive(Debug, Deserialize)]
pub(super) struct Promotion {
    /// The conditions have to be held for so long.
    pub automatic_after_days: f64,
    /// The part of its people under which a domain may lose its rank…
    pub fall_below: f64,
    /// …after so long.
    pub grace_days: f64,
}

/// What a building asks of its cell.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Needs {
    pub rank: Rank,
    pub access: Access,
    pub on: Option<Ground>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// It touches a street.
    Street,
    /// The same, or another dwelling does for it.
    Dwelling,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ground {
    /// Nothing tells these three yet: the game has no deposits.
    Deposit,
    Rock,
    Loose,
    Shore,
}

fn read(file: &str) -> Result<Territory, String> {
    #[derive(Deserialize)]
    struct File {
        placement: Placement,
        parcels: Cut,
        expansion: Expansion,
        ranks: Vec<RankEntry>,
        promotion: Promotion,
        workshops: Vec<String>,
        refusals: HashMap<String, String>,
        ground_fr: HashMap<Ground, String>,
        buildings: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct RankEntry {
        slug: Rank,
        name_fr: String,
        people: u32,
        #[serde(default)]
        needs: Vec<String>,
        #[serde(default)]
        workshops: u32,
    }
    #[derive(Deserialize)]
    struct Entry {
        slug: String,
        #[serde(flatten)]
        needs: Needs,
    }
    let file: File = serde_json::from_str(file).map_err(|e| e.to_string())?;
    let kind = |name: &String| {
        BuildingTypeEnum::iter().find(|kind| slug(*kind) == *name).ok_or_else(|| format!("{name}: no such building"))
    };
    let rule = |one: RankEntry| {
        let needs = one.needs.iter().map(kind).collect::<Result<_, _>>()?;
        Ok(RankRule { slug: one.slug, name_fr: one.name_fr, people: one.people, needs, workshops: one.workshops })
    };
    let ranks: Vec<RankRule> = file.ranks.into_iter().map(rule).collect::<Result<_, String>>()?;
    let workshops = file.workshops.iter().map(kind).collect::<Result<_, _>>()?;
    let mut needs: HashMap<_, _> = file.buildings.into_iter().map(|one| (one.slug, one.needs)).collect();
    let mut buildings = HashMap::new();
    for kind in BuildingTypeEnum::iter() {
        let slug = slug(kind);
        buildings.insert(kind, needs.remove(&slug).ok_or_else(|| format!("{slug} is missing"))?);
    }
    match needs.keys().next() {
        Some(slug) => Err(format!("{slug}: no such building")),
        None => Ok(Territory {
            placement: file.placement,
            parcels: file.parcels,
            expansion: file.expansion,
            ranks,
            promotion: file.promotion,
            workshops,
            buildings,
            refusals: file.refusals,
            ground: file.ground_fr,
        }),
    }
}

/// The name of a building in the seed files: the one it has here, in camel case.
pub(super) fn slug(kind: BuildingTypeEnum) -> String {
    let name = format!("{kind:?}");
    name[..1].to_lowercase() + &name[1..]
}
