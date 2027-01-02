//! What a player knows of the rank of their domain and of the land that it keeps.

use serde::{Deserialize, Serialize};

use crate::grid::GridCell;
use crate::territory::{Condition, Rank};
use crate::{Manner, TerrainChunkId};

/// Each time it changes. Times are in seconds since 1970. Nothing without a domain.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct StandingMsg(pub Option<Standing>);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Standing {
    pub rank: Rank,
    /// What the next rank asks for, whether it is there or not. Empty at the last one.
    pub conditions: Vec<Condition>,
    /// When the domain gets it, if it keeps all that.
    pub rises_at: Option<f64>,
    /// When the domain loses its rank, if nobody comes.
    pub falls_at: Option<f64>,
    /// From the first one outwards.
    pub parcels: Vec<ParcelView>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ParcelView {
    /// A cell of it that is theirs.
    pub cell: GridCell,
    /// The first one asks for nothing and is never lost.
    pub home: bool,
    /// From 0 to 100.
    pub condition: u8,
    /// Hours of guard that it asks for each week.
    pub hours: f64,
    /// The guard is done until then.
    pub kept_until: f64,
    /// A neighbour may take it.
    pub contestable: bool,
}

/// Tell me again.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct LookAtStandingMsg;

/// These people, on this cell, go and guard the parcels that ask for it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GuardLandMsg {
    pub chunk_id: TerrainChunkId,
    pub cell: GridCell,
    pub unit_ids: Vec<u64>,
    pub manner: Manner,
}
