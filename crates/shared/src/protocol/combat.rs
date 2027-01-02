//! A fight as a player follows it, and what they choose. The server computes everything; the
//! client only shows it.

use serde::{Deserialize, Serialize};

use crate::combat::{Action, Event, GroupEvent, GroupKind, GroupOrder, Posture, Reaction, Severity};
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
    pub duel: Option<Duel>,
}

/// What a duel shows besides. Nothing of what the other one chooses, not even that they did.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Duel {
    /// The place of the player's own lord.
    pub mine: usize,
    /// In the order of the fighters.
    pub lords: Vec<Duelist>,
    /// Who strikes first if both do the same, chance aside.
    pub first: Option<usize>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Duelist {
    pub face: Face,
    /// Their domain, if they have one.
    pub domain: Option<String>,
    pub arms: String,
    pub vigor: i32,
    pub dexterity: i32,
    pub perception: i32,
}

/// The portrait of a lord, for those who do not know them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Face {
    /// See `UnitData::portrait_layers`.
    pub layers: Option<String>,
    pub avatar: Option<String>,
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
    /// The reaction that goes by itself. Nobody knows that of an enemy.
    pub habit: Option<Reaction>,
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
    /// A duel is offered: by the one at this place, and the other has so many seconds to accept.
    Challenge { by: usize, seconds: f32 },
    /// The other one chooses how to react to this blow: nothing says how they can.
    Watch { seconds: f32, by: usize, on: usize, action: Action },
    Over { won: bool, report: Vec<String> },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct FightChoiceMsg {
    pub id: u64,
    pub choice: Choice,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// Go home rather than fight, before it begins. In a duel: refuse it, or take the challenge back.
    Leave,
    /// Fight by turns, or without waiting; it can change on the way. In a duel: accept it.
    Turns(bool),
    Order { by: usize, action: Action, target: Option<usize> },
    /// To the blow that comes; in continuous, to the next ones.
    React { on: usize, reaction: Reaction },
    /// In a battle: what a group does, until told otherwise. Without a target, the nearest enemy.
    Group { group: usize, order: GroupOrder, target: Option<usize> },
    /// In a battle: our lord fights beside this group, or looks on.
    Beside(Option<usize>),
    /// In a battle: every order is given.
    Ready,
}

/// People who fight together, and the one of them who leads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Troop {
    pub id: u64,
    pub officer: Option<u64>,
    pub members: Vec<u64>,
}

/// All the groups of a player, each time they change.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TroopsMsg(pub Vec<Troop>);

/// A group is now made of these people: a new one without a number, no more without anyone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SetTroopMsg {
    pub id: Option<u64>,
    pub officer: Option<u64>,
    pub members: Vec<u64>,
}

/// What a player is told of a battle of theirs, each time it changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BattleMsg {
    /// As the one of a fight.
    pub id: u64,
    pub cell: GridCell,
    /// The side of the player.
    pub mine: u8,
    /// Who leads each side.
    pub sides: [String; 2],
    pub turn: u32,
    pub stage: BattleStage,
    /// In the order of the places that the log names.
    pub groups: Vec<GroupView>,
    /// Who should act first, chance aside: a forecast.
    pub order: Vec<(usize, f32)>,
    /// What happened in the last turn.
    pub log: Vec<GroupEvent>,
    /// The cover of the cells around, by slug. Those that are missing are meadow.
    pub ground: Vec<(GridCell, String)>,
    /// The lord of the player can fight: nobody wounded them.
    pub lord_able: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GroupView {
    pub side: u8,
    /// The one of their officer, or of the band.
    pub name: String,
    pub face: Option<Face>,
    /// Nothing for those in the woods, whom nobody can count.
    pub kind: Option<GroupKind>,
    pub shields: bool,
    pub count: Option<u32>,
    pub first: u32,
    pub cells: Vec<GridCell>,
    pub officer: bool,
    /// Our lord is with them.
    pub lord: bool,
    pub routs: bool,
    /// It is still there.
    pub active: bool,
    /// What an enemy must not know.
    pub ours: Option<OwnGroup>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OwnGroup {
    pub morale: f32,
    pub allowed: Vec<GroupOrder>,
    /// What it will do, and against whom; `chosen`: the player said so.
    pub order: GroupOrder,
    pub target: Option<usize>,
    pub chosen: bool,
    /// The chance that our lord is wounded beside them before the end.
    pub risk: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum BattleStage {
    /// Offered by the first side; the other has so many seconds to accept.
    Challenge { seconds: f32 },
    /// Both sides choose at the same time. `ready`: this player is done.
    Choose { seconds: f32, ready: bool },
    /// A group of ours is struck: by whom, and the real chance of each reaction.
    React {
        seconds: f32,
        by: usize,
        on: usize,
        order: GroupOrder,
        choices: Vec<(Reaction, f32)>,
        /// The one that goes by itself.
        usual: Option<Reaction>,
    },
    /// The other side chooses how to react to this blow.
    Watch { seconds: f32, by: usize, on: usize, order: GroupOrder },
    Over { won: bool, report: Vec<String> },
}

/// A lord defies the one of another player: alone, on their cell or on a neighbour, or from further
/// away with their groups.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct ChallengeMsg {
    pub player_id: u64,
    pub battle: bool,
}

/// How far a lord can offer a battle, in cells, and how far from them their groups hear them.
pub const BATTLE_REACH: i32 = 8;
pub const CALL_REACH: i32 = 5;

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
