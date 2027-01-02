//! A fight as a player follows it, and what they choose. The server computes everything; the
//! client only shows it.

use serde::{Deserialize, Serialize};

use crate::combat::{Action, Event, Posture, Reaction, Severity};
use crate::grid::GridCell;

/// What a player is told of a fight of theirs, each time it changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FightMsg {
    /// Its number for the client, for as long as the server runs.
    pub id: u64,
    pub cell: GridCell,
    /// Their people first, in the order of the places that the log names.
    pub fighters: Vec<FighterView>,
    pub turn: u32,
    pub stage: Stage,
    /// Turns are advised.
    pub dangerous: bool,
    /// The last lines of the log, and the rank of the first one.
    pub log: Vec<Event>,
    pub rank: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FighterView {
    /// Of a person; a beast has its slug.
    pub unit_id: Option<u64>,
    pub name: String,
    pub foe: Option<String>,
    pub life: i32,
    pub max_life: i32,
    /// Parts of five.
    pub breath: u8,
    pub stands: bool,
    /// The reaction that goes by itself.
    pub habit: Reaction,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Stage {
    /// It has not begun. Without an answer in so many seconds, it begins if `fights`, or else they
    /// go home.
    Offer { fights: bool, seconds: f32 },
    /// Nobody waits.
    Continuous,
    /// Each one may choose, for so many seconds: their place, what they can do, and whether the
    /// server has their order.
    Choose { seconds: f32, who: Vec<(usize, Vec<Action>, bool)> },
    /// A blow comes: from whom, on whom, and the real chance of each reaction.
    React {
        seconds: f32,
        by: usize,
        on: usize,
        action: Action,
        choices: Vec<(Reaction, f32)>,
        /// The one that goes by itself.
        usual: Option<Reaction>,
    },
    Over { won: bool, report: Vec<String> },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct FightChoiceMsg {
    pub id: u64,
    pub choice: Choice,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// Go home rather than fight, before it begins.
    Leave,
    /// Fight by turns, or without waiting; it can change on the way.
    Turns(bool),
    Order { by: usize, action: Action, target: Option<usize> },
    /// To the blow that comes; in continuous, to the next ones.
    React { on: usize, reaction: Reaction },
}

/// What someone does when nobody chooses for them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Stance {
    pub posture: Posture,
    /// Nothing: the best one for them.
    pub reaction: Option<Reaction>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SetStanceMsg {
    pub unit_id: u64,
    pub stance: Stance,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WoundState {
    pub severity: Severity,
    /// The species that gave it.
    pub cause: String,
    /// Real seconds until it is healed.
    pub heals_in: u64,
    pub healer: Option<String>,
}
