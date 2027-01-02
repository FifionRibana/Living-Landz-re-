use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use shared::BuildingTypeEnum;
use shared::grid::GridCell;
use shared::protocol::messages::DomainMsg;
use shared::territory::Owner;

/// Who holds the land around, as the server last told.
#[derive(Resource, Default)]
pub struct Domain {
    pub ours: HashSet<GridCell>,
    others: HashMap<GridCell, String>,
    /// Our buildings that no street reaches.
    pub isolated: Vec<(GridCell, Option<BuildingTypeEnum>)>,
    pub markets: Vec<GridCell>,
    /// The server has spoken: until then, nobody knows.
    told: bool,
}

impl From<DomainMsg> for Domain {
    fn from(said: DomainMsg) -> Self {
        let named = |other: shared::protocol::messages::Neighbour| {
            other.cells.into_iter().map(move |cell| (cell, other.name.clone()))
        };
        Self {
            ours: said.cells.into_iter().collect(),
            others: said.others.into_iter().flat_map(named).collect(),
            isolated: said.isolated.into_iter().map(|(cell, id)| (cell, BuildingTypeEnum::from_id(id))).collect(),
            markets: said.markets,
            told: true,
        }
    }
}

impl Domain {
    pub fn owner(&self, cell: &GridCell) -> Option<Owner> {
        self.told.then(|| match cell {
            cell if self.ours.contains(cell) => Owner::Us,
            cell if self.others.contains_key(cell) => Owner::Another,
            _ => Owner::Nobody,
        })
    }

    /// The name of the other domain that holds a cell.
    pub fn other(&self, cell: &GridCell) -> &str {
        self.others.get(cell).map_or("", String::as_str)
    }

    /// How far the nearest market is, in cells. Nothing as long as there is none.
    pub fn to_market(&self, cell: &GridCell) -> Option<u32> {
        self.markets.iter().map(|market| market.to_hex().unsigned_distance_to(cell.to_hex())).min()
    }
}
