//! Enlarging the domain: what the player is told of it, and what they ask.

use serde::{Deserialize, Serialize};

use crate::grid::GridCell;
use crate::territory::Stage;

/// All that a player knows about growing, each time it changes. Never the shape of the land they
/// do not hold yet, nor how much of it is left to mark out, nor when it will be over.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ExpansionMsg {
    /// What the domain has, and what it needs for the next parcel. Nothing without a domain.
    pub stage: Option<(Stage, Stage)>,
    /// Where a team may be sent: cells of ours. None while one is away.
    pub sides: Vec<GridCell>,
    /// Those of them that lead to a parcel whose master no longer guards it.
    pub weak: Vec<GridCell>,
    pub team: Option<TeamView>,
    /// How the last one ended, until the player has read it.
    pub report: Option<Report>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TeamView {
    pub surveyor: Option<u64>,
    /// All of them.
    pub people: Vec<u64>,
    pub cell: GridCell,
    /// The posts already set, in their order.
    pub posts: Vec<GridCell>,
    /// When they may be back, at the earliest and at the latest, in seconds since 1970. As the first
    /// guess, it knows nothing of the land.
    pub back: [f64; 2],
    /// Rations left.
    pub food: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Report {
    /// The land is theirs: how many cells, how many of wood and of water, and the trees that grow
    /// most, as far as the surveyor can tell.
    Done { posts: Vec<GridCell>, cells: u32, wood: u32, water: u32, trees: Option<Vec<i16>> },
    /// It was another's.
    Taken { by: Option<String>, at: GridCell },
    Recalled,
    /// Nobody is left to go on.
    Lost,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum SurveyMsg {
    /// Tell me again: the domain may have grown.
    Look,
    Leave { side: GridCell, surveyor: u64, helpers: Vec<u64> },
    Recall,
    /// The report was read.
    Read,
}
