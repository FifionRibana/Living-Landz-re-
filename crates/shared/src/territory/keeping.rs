//! Keeping the land that one has: each parcel asks for some hours of guard a week, and goes bad
//! without them. At the end a neighbour may mark it out, but nobody loses it by themselves.

use serde::Deserialize;

use super::TERRITORY;

#[derive(Debug, Deserialize)]
pub(super) struct Hours {
    home: f64,
    base: f64,
    per_step: f64,
    step_from: i32,
}

/// The state of a parcel, from 0 to 100, when it was last looked at. Times are in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keep {
    pub condition: f64,
    /// When it was so.
    pub at: f64,
    /// The guard is done until then.
    pub until: f64,
}

/// The hours of guard that a parcel asks for each week. `steps`: how many parcels one goes through
/// from the first one.
pub fn hours_a_week(steps: i32) -> f64 {
    let hours = &TERRITORY.expansion.upkeep_hours_per_week;
    if steps == 0 { hours.home } else { hours.base * hours.per_step.powi(steps - hours.step_from) }
}

impl Keep {
    /// Brings it to a later time. `week`: how long one lasts.
    pub fn pass(&mut self, now: f64, week: f64) {
        let rule = &TERRITORY.expansion;
        let now = now.max(self.at);
        let kept = (self.until.clamp(self.at, now) - self.at) / week;
        let left = (now - self.at) / week - kept;
        let better = (self.condition + rule.condition_back_per_week * kept).min(100.0);
        self.condition = (better - rule.condition_lost_per_week * left).max(0.0);
        self.at = now;
    }

    /// Hours of guard are done there, now.
    pub fn guard(&mut self, now: f64, week: f64, hours: f64, steps: i32) {
        self.pass(now, week);
        let asked = hours_a_week(steps);
        if asked > 0.0 {
            self.until = self.until.max(now) + hours / asked * week;
        }
    }

    /// Whether people should go there again: a guard is done a little ahead.
    pub fn is_due(&self, now: f64, week: f64, steps: i32) -> bool {
        hours_a_week(steps) > 0.0 && self.until < now + TERRITORY.expansion.guard_ahead_days / 7.0 * week
    }
}

/// A neighbour may mark out a parcel in this state.
pub fn is_contestable(condition: f64) -> bool {
    condition < TERRITORY.expansion.contestable_below
}
