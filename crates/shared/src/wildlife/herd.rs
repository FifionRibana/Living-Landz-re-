use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::settings::ORDINARY_HUNGER;
use super::{Diet, Species, TRACE, WILDLIFE, Zone};
use crate::grid::GridCell;

/// Animals that walk together. The server knows none of them one by one.
#[derive(Debug, Clone, PartialEq)]
pub struct Herd {
    pub id: u64,
    pub species: i16,
    pub count: u16,
    /// Where it is, or arrives at `arrives_at`.
    pub cell: GridCell,
    pub den: GridCell,
    /// From 0 to 1.
    pub hunger: f64,
    pub mood: Mood,
    /// Its last cells, the latest at the end.
    pub trace: Vec<GridCell>,
    /// Where it was chased from.
    pub avoids: Vec<Avoided>,
    /// When it decides again, in seconds since 1970.
    pub arrives_at: f64,
    /// No hunt before.
    pub hunts_at: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Avoided {
    pub q: i32,
    pub r: i32,
    /// In seconds since 1970.
    pub until: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    /// Asleep for the winter.
    Den,
    Rest,
    Graze,
    Roam,
    Stalk,
    Flee,
}

impl Herd {
    /// The zone that counts it, wherever it walks.
    pub fn home(&self) -> Zone {
        Zone::of(self.den)
    }

    pub fn go(&mut self, cell: GridCell, mood: Mood) {
        self.trace.push(self.cell);
        let old = self.trace.len().saturating_sub(TRACE);
        self.trace.drain(..old);
        self.cell = cell;
        self.mood = mood;
    }

    /// Time makes the hunters hungrier, and no one else.
    pub fn wait(&mut self, species: &Species, days: f64) {
        if let Some(hunger) = WILDLIFE.hunger_per_day.get(&species.slug) {
            self.hunger = (self.hunger + hunger * days).min(1.0);
        }
    }
}

/// The least that makes a herd.
pub fn least(species: &Species) -> f64 {
    (f64::from(species.params.group[0]) * 0.6).max(1.0)
}

/// Puts some animals in herds, near a den. Too few to make one are left out. `draw` gives numbers
/// from 0 to 1.
pub fn gather(
    species: &Species,
    mut count: u16,
    forest: &[GridCell],
    open: &[GridCell],
    mut draw: impl FnMut() -> f64,
) -> Vec<Herd> {
    let (liked, other) = if species.params.diet == Diet::Grass { (open, forest) } else { (forest, open) };
    let places = if liked.is_empty() { other } else { liked };
    let [small, large] = species.params.group;
    let mut herds = Vec::new();
    while !places.is_empty() && f64::from(count) >= least(species) {
        let size = count.min(small + (draw() * f64::from(large - small + 1)) as u16);
        count -= size;
        let den = places[(draw() * places.len() as f64) as usize];
        let hunger = draw() * 0.6;
        herds.push(Herd {
            id: 0,
            species: species.id,
            count: size,
            cell: den,
            den,
            hunger: if WILDLIFE.hunger_per_day.contains_key(&species.slug) { hunger } else { ORDINARY_HUNGER },
            mood: Mood::Rest,
            trace: Vec::new(),
            avoids: Vec::new(),
            arrives_at: 0.0,
            hunts_at: 0.0,
        });
    }
    herds
}
