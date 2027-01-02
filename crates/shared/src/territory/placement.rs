//! The one rule that says whether something may stand on a cell. Every way to put a building, a
//! field or a street goes through it.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet, VecDeque};

use super::{Access, Ground, Rank, TERRITORY};
use crate::grid::GridCell;
use crate::{BiomeTypeEnum, BuildingTypeEnum};

/// What is known of a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Land {
    pub biome: BiomeTypeEnum,
    pub owner: Owner,
    /// What stands there, a site included.
    pub built: Option<BuildingTypeEnum>,
    pub field: bool,
    /// A street goes through its centre.
    pub street: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Nobody,
    Us,
    Another,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Building(BuildingTypeEnum),
    Field,
    Street,
}

/// Why something may not stand on a cell: the first thing to put right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Refusal {
    /// The cell, or one that matters around it, has not been seen yet.
    Unknown,
    Water,
    OtherDomain,
    Outside,
    Occupied,
    Rank(Rank),
    Ground(Ground),
    NoStreet,
    TooDeep,
}

impl Refusal {
    /// What is said to the player. `owner` is the other domain.
    pub fn phrase(self, owner: &str) -> String {
        let (name, detail) = match self {
            Self::Unknown => ("Unknown", ""),
            Self::Water => ("Water", ""),
            Self::OtherDomain => ("OtherDomain", owner),
            Self::Outside => ("Outside", ""),
            Self::Occupied => ("Occupied", ""),
            Self::Rank(rank) => {
                let rank = TERRITORY.ranks.iter().find(|one| one.slug == rank);
                let rank = rank.map_or(String::new(), |one| one.name_fr.to_lowercase());
                return TERRITORY.refusals["Rank"].replace("{}", &rank);
            }
            Self::Ground(ground) => ("Ground", TERRITORY.ground[&ground].as_str()),
            Self::NoStreet => ("NoStreet", ""),
            Self::TooDeep => ("TooDeep", ""),
        };
        TERRITORY.refusals[name].replace("{}", detail)
    }
}

/// Whether something may stand on a cell. `land` says what is known of any cell, nothing where
/// nobody has looked yet.
pub fn place(
    cell: &GridCell,
    wanted: Wanted,
    rank: Rank,
    land: &impl Fn(&GridCell) -> Option<Land>,
) -> Result<(), Refusal> {
    stand(cell, wanted, rank, land)?;
    reach(cell, wanted, land)
}

/// The part of the rule about the cell itself.
pub fn stand(
    cell: &GridCell,
    wanted: Wanted,
    rank: Rank,
    land: &impl Fn(&GridCell) -> Option<Land>,
) -> Result<(), Refusal> {
    let here = land(cell).ok_or(Refusal::Unknown)?;
    let needs = needs(wanted);
    let quay = needs.and_then(|needs| needs.on) == Some(Ground::Shore);
    let around = |wet: bool| cell.neighbors().iter().filter_map(land).any(|next| is_water(next.biome) == wet);
    // A quay may have its feet in the water, and a street goes over a river.
    let allowed = quay && around(false) || wanted == Wanted::Street && here.biome == BiomeTypeEnum::River;
    if is_water(here.biome) && !allowed {
        return Err(Refusal::Water);
    }
    match here.owner {
        Owner::Another => return Err(Refusal::OtherDomain),
        Owner::Nobody if wanted != Wanted::Street => return Err(Refusal::Outside),
        _ => {}
    }
    if wanted != Wanted::Street && (here.built.is_some() || here.field) {
        return Err(Refusal::Occupied);
    }
    match needs {
        Some(needs) if needs.rank > rank => Err(Refusal::Rank(needs.rank)),
        Some(_) if quay && !is_water(here.biome) && !around(true) => Err(Refusal::Ground(Ground::Shore)),
        _ => Ok(()),
    }
}

/// The part of the rule about the streets around.
pub fn reach(
    cell: &GridCell,
    wanted: Wanted,
    land: &impl Fn(&GridCell) -> Option<Land>,
) -> Result<(), Refusal> {
    let (among, limit): (fn(&Land) -> bool, u32) = match (wanted, needs(wanted).map(|needs| needs.access)) {
        (Wanted::Field, _) => (|land| land.field, TERRITORY.placement.field_depth),
        (_, Some(Access::Dwelling)) => (|land| land.built.is_some_and(is_dwelling), TERRITORY.placement.dwelling_depth),
        (_, Some(Access::None)) => return Ok(()),
        // Nothing stands for the others: they touch the street themselves.
        _ => (|_| false, 1),
    };
    // Streets start from a street, or from the camp.
    let starts = |land: &Land| {
        land.street || wanted == Wanted::Street && land.built == Some(BuildingTypeEnum::Campement)
    };
    match depth(cell, starts, among, land) {
        Ok(steps) if steps > limit => Err(Refusal::TooDeep),
        Ok(_) => Ok(()),
        Err(why) => Err(why),
    }
}

/// How many steps from a street a cell is, through its like: 0 on it, 1 beside it.
fn depth(
    cell: &GridCell,
    starts: impl Fn(&Land) -> bool,
    among: impl Fn(&Land) -> bool,
    land: &impl Fn(&GridCell) -> Option<Land>,
) -> Result<u32, Refusal> {
    if land(cell).is_some_and(|here| starts(&here)) {
        return Ok(0);
    }
    let mut seen = HashSet::from([*cell]);
    let mut left = VecDeque::from([(*cell, 1)]);
    let mut blind = false;
    while let Some((at, steps)) = left.pop_front() {
        let mut next = Vec::new();
        for cell in at.neighbors() {
            match land(&cell) {
                Some(here) if starts(&here) => return Ok(steps),
                Some(here) if among(&here) && seen.insert(cell) => next.push((cell, steps + 1)),
                Some(_) => {}
                None => blind = true,
            }
        }
        left.extend(next);
    }
    Err(if blind { Refusal::Unknown } else { Refusal::NoStreet })
}

/// Whether a street may go through these cells, in this order: each of them may hold one, and it
/// starts somewhere from another street or from the camp.
pub fn lay(path: &[GridCell], land: &impl Fn(&GridCell) -> Option<Land>) -> Result<(), (GridCell, Refusal)> {
    for cell in path {
        stand(cell, Wanted::Street, Rank::City, land).map_err(|why| (*cell, why))?;
    }
    let mut why = (path[0], Refusal::NoStreet);
    for cell in path {
        match reach(cell, Wanted::Street, land) {
            Ok(()) => return Ok(()),
            Err(Refusal::Unknown) => why = (*cell, Refusal::Unknown),
            Err(_) => {}
        }
    }
    Err(why)
}

/// The shortest way from a cell to another one along the streets, each given by its two ends.
pub fn along(streets: &[[GridCell; 2]], from: GridCell, to: GridCell) -> Option<Vec<GridCell>> {
    let mut before = HashMap::from([(from, from)]);
    let mut left = VecDeque::from([from]);
    while let Some(at) = left.pop_front() {
        if at == to {
            let mut way = vec![to];
            while way[way.len() - 1] != from {
                way.push(before[&way[way.len() - 1]]);
            }
            way.reverse();
            return (way.len() > 1).then_some(way);
        }
        for [a, b] in streets {
            let next = if *a == at { *b } else if *b == at { *a } else { continue };
            if let Entry::Vacant(free) = before.entry(next) {
                free.insert(at);
                left.push_back(next);
            }
        }
    }
    None
}

/// The buildings that would have no street any more without these pieces of street.
pub fn cut_off(
    buildings: impl IntoIterator<Item = (GridCell, BuildingTypeEnum)>,
    streets: &[[GridCell; 2]],
    way: &[GridCell],
    land: &impl Fn(&GridCell) -> Option<Land>,
) -> Vec<GridCell> {
    let gone = |ends: &[GridCell; 2]| way.windows(2).any(|pair| pair == ends || pair == [ends[1], ends[0]]);
    let left: HashSet<_> = streets.iter().filter(|ends| !gone(ends)).flatten().copied().collect();
    let after = |cell: &GridCell| land(cell).map(|land| Land { street: left.contains(cell), ..land });
    let lost = |(cell, kind): &(GridCell, BuildingTypeEnum)| {
        !is_isolated(cell, *kind, land) && is_isolated(cell, *kind, &after)
    };
    buildings.into_iter().filter(lost).map(|(cell, _)| cell).collect()
}

/// Whether what stands on a cell is there without a street. It stays, and people work less well.
pub fn is_isolated(cell: &GridCell, kind: BuildingTypeEnum, land: &impl Fn(&GridCell) -> Option<Land>) -> bool {
    matches!(reach(cell, Wanted::Building(kind), land), Err(Refusal::NoStreet | Refusal::TooDeep))
}

/// The time lost on the way to the market, in part of the work.
pub fn lost_on_the_way(cells: u32) -> f64 {
    let distance = &TERRITORY.placement.distance;
    f64::from(cells) * distance.per_cell * distance.street_factor.dirt
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Green,
    Yellow,
    Red,
}

pub fn way(lost: f64) -> Way {
    let distance = &TERRITORY.placement.distance;
    match lost {
        lost if lost <= distance.green_up_to => Way::Green,
        lost if lost <= distance.yellow_up_to => Way::Yellow,
        _ => Way::Red,
    }
}

pub fn is_dwelling(kind: BuildingTypeEnum) -> bool {
    TERRITORY.buildings[&kind].access == Access::Dwelling
}

pub fn is_water(biome: BiomeTypeEnum) -> bool {
    use BiomeTypeEnum::*;
    matches!(biome, Ocean | DeepOcean | Lake | River)
}

fn needs(wanted: Wanted) -> Option<super::Needs> {
    match wanted {
        Wanted::Building(kind) => TERRITORY.buildings.get(&kind).copied(),
        _ => None,
    }
}
