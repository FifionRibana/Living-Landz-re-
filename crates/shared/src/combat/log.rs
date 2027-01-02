use serde::{Deserialize, Serialize};

use super::*;

/// A line of the log: who, and what. The words come when it is shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub turn: u32,
    /// Places among the fighters: `{a}` and `{d}` in the sentences.
    pub by: Option<usize>,
    pub on: Option<usize>,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum What {
    Strike(Strike),
    Miss,
    Approach,
    Guard,
    Flee { success: bool },
    Yield,
    Down,
    /// They fell before they could act.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strike {
    pub action: Action,
    /// Nothing for someone out of breath.
    pub reaction: Option<Reaction>,
    pub success: bool,
    /// The chance that the reaction had.
    pub odds: f64,
    /// Life lost: `{n}`, then `{r}` for the attacker.
    pub lost: i32,
    pub returned: i32,
    /// What is left to the one struck.
    pub life: i32,
}

impl What {
    /// The name of its sentences in `combat.json`.
    pub fn key(&self) -> String {
        let end = |success: bool| if success { "success" } else { "fail" };
        match self {
            Self::Strike(strike) => {
                let reaction = strike.reaction.map_or("none", Reaction::slug);
                format!("strike.{reaction}.{}", end(strike.success))
            }
            Self::Flee { success } => format!("flee.{}", end(*success)),
            Self::Miss => "shoot.miss".into(),
            Self::Approach => "approach".into(),
            Self::Guard => "guard".into(),
            Self::Yield => "yield".into(),
            Self::Down => "down".into(),
            Self::Cancelled => "cancelled".into(),
        }
    }

    /// Its sentence. `rank`: its place in the log, so that everyone reads the same one.
    pub fn sentence(&self, rank: usize) -> Option<&'static str> {
        let sentences = COMBAT.log.get(&self.key())?;
        sentences.get(rank % sentences.len().max(1)).map(String::as_str)
    }
}
