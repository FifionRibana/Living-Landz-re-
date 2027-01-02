//! How a domain grows: what it takes to send a team out, how fast it goes, and what is told before
//! it leaves. The limits of the land it goes to are the server's secret: nothing here knows them.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::TERRITORY;

#[derive(Debug, Deserialize)]
pub struct Expansion {
    /// For the second parcel, the third…
    needs: Vec<Stage>,
    /// For those after the last one named, from one to the next.
    then_times: Stage,
    pub helpers_max: usize,
    hours_per_cell: f64,
    slow: HashMap<Soil, f64>,
    speed: Speed,
    per_helper: f64,
    /// Of work.
    pub hours_a_day: f64,
    /// To get ready and go there.
    pub start_hours: f64,
    guess_cells: [f64; 2],
    /// How much slower than in the open the longest of the guesses is.
    guess_slow: f64,
    pub food_per_person_day: f64,
    refund_when_taken: f64,
    /// For each parcel, to keep it.
    pub(super) upkeep_hours_per_week: super::keeping::Hours,
    /// People go and guard a parcel when what was done there lasts less than that.
    pub(super) guard_ahead_days: f64,
    pub condition_lost_per_week: f64,
    pub(super) condition_back_per_week: f64,
    pub(super) contestable_below: f64,
    /// The level from which a surveyor says what grows there.
    pub clue_level: f64,
}

/// What a domain has, or needs: inhabitants, dwellings, and days since its last parcel.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub struct Stage {
    pub people: f64,
    pub dwellings: f64,
    pub days: f64,
}

#[derive(Debug, Deserialize)]
struct Speed {
    base: f64,
    per_level: f64,
}

/// What a team walks through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Soil {
    Plain,
    Field,
    Forest,
    Rock,
    River,
    Sea,
}

impl Stage {
    /// Nothing is missing.
    pub fn covers(&self, needed: &Stage) -> bool {
        self.people >= needed.people && self.dwellings >= needed.dwellings && self.days >= needed.days
    }

    /// In words, or nothing when all is there.
    pub fn lacks(&self, needed: &Stage) -> Option<String> {
        let parts = [
            (needed.people - self.people, "habitant"),
            (needed.dwellings - self.dwellings, "logis"),
            (needed.days - self.days, "jour"),
        ];
        let parts: Vec<String> = parts
            .into_iter()
            .filter(|(missing, _)| *missing > 0.0)
            .map(|(missing, what)| {
                let missing = missing.ceil();
                let plural = if missing > 1.0 && what != "logis" { "s" } else { "" };
                format!("{missing} {what}{plural}")
            })
            .collect();
        let (last, others) = parts.split_last()?;
        let all = if others.is_empty() { last.clone() } else { format!("{} et {last}", others.join(", ")) };
        Some(format!("Il manque encore {all}"))
    }
}

/// What it takes to get one more parcel, for a domain that has some.
pub fn needs(held: usize) -> Stage {
    let Expansion { needs, then_times, .. } = &TERRITORY.expansion;
    let held = held.max(1);
    let mut stage = needs[held.min(needs.len()) - 1];
    for _ in needs.len()..held {
        stage.people *= then_times.people;
        stage.dwellings *= then_times.dwellings;
        stage.days *= then_times.days;
    }
    let Stage { people, dwellings, days } = stage;
    Stage {
        people: people.round_ties_even(),
        dwellings: dwellings.round_ties_even(),
        days: days.round_ties_even(),
    }
}

/// How fast a team goes, from the level of its surveyor.
fn speed(level: f64, helpers: usize) -> f64 {
    let Expansion { speed, per_helper, helpers_max, .. } = &TERRITORY.expansion;
    (speed.base + speed.per_level * level) * (1.0 + per_helper * helpers.min(*helpers_max) as f64)
}

/// The hours of work that the post of a cell takes, with the way to it.
pub fn hours(soil: Soil, level: f64, helpers: usize) -> f64 {
    let Expansion { hours_per_cell, slow, .. } = &TERRITORY.expansion;
    hours_per_cell * slow.get(&soil).unwrap_or(&1.0) / speed(level, helpers)
}

/// How many days the player is told it may take, at least and at most. It is the same for any
/// land: the true one must not show.
pub fn guess(level: f64, helpers: usize) -> [f64; 2] {
    let all = &TERRITORY.expansion;
    let days = |cells: f64, slow: f64| {
        let hours = all.start_hours + cells * all.hours_per_cell * slow / speed(level, helpers);
        (hours / all.hours_a_day * 10.0).round_ties_even() / 10.0
    };
    [days(all.guess_cells[0], 1.0), days(all.guess_cells[1], all.guess_slow)]
}

/// The rations that a team takes along: enough for the longest of the guesses.
pub fn rations(level: f64, helpers: usize) -> f64 {
    let people = (helpers + 1) as f64;
    (people * guess(level, helpers)[1] * TERRITORY.expansion.food_per_person_day).ceil()
}

/// What a team that got nothing brings back of its rations.
pub fn rations_back(packed: f64, left: f64) -> f64 {
    left.min(packed * TERRITORY.expansion.refund_when_taken)
}
