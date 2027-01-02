use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::{FARMING, Plant, growth_per_day, month, restore};
use crate::TerrainChunkId;
use crate::goods::{day_of_year, temperature};
use crate::grid::GridCell;

/// A cultivated cell: a row of `farming.fields`. What changes with time was right at
/// `computed_at`, and [`Field::pass`] brings it further.
#[derive(Debug, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct Field {
    pub cell: GridCell,
    pub chunk: TerrainChunkId,
    /// Nothing: at rest.
    pub crop: Option<i16>,
    pub farm: Option<u64>,
    /// Of its rows, in whole degrees from 0 to 179: two cells are of the same field when they
    /// have the same crop and the same angle.
    pub row_angle: i16,
    pub state: FieldState,
    /// From 0 to 1. At rest, the part of the rest that is over.
    pub growth: f64,
    /// The part of the upkeep that was done, from 0 to 1.
    pub care: f64,
    pub fertility: f64,
    /// Days spent ripe; for an orchard, days since it was last picked.
    pub waiting_days: f64,
    /// Of an orchard.
    pub age_days: f64,
    /// The part of the harvest that wild animals ate, from 0 to 1.
    pub eaten: f64,
    /// A fence stops the deer and the boars.
    pub fenced: bool,
    /// What to grow next, in order. 0 is a rest.
    pub rotation: Vec<i16>,
    /// Seconds since 1970.
    pub computed_at: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum FieldState {
    /// Chosen by the player, never worked yet.
    Marked,
    Ploughed,
    /// Sown, or planted for an orchard: the only one that grows.
    Sown,
    /// Harvested, to be ploughed.
    Cut,
    /// Killed by the frost, to be ploughed.
    Frozen,
}

/// What a chunk tells of its fields.
#[derive(Debug, Clone, Default, Encode, Decode)]
pub struct Countryside {
    /// Temperature of the year, in °C.
    pub mean: f64,
    /// Those given back to the grass too, for their soil.
    pub fields: Vec<Field>,
}

/// The weather of a place, as long as there is no real one: an ordinary year.
#[derive(Debug, Clone, Copy)]
pub struct Climate {
    /// Of the year, in °C.
    pub mean: f64,
    /// From 0, dry, to 1, flooded.
    pub water: f64,
    /// The day of the year now, with its part gone by. 0 is the start of January 1st.
    pub today: f64,
    /// How many times faster things go, in dev mode. The seasons stay those of the calendar.
    pub speed: f64,
}

impl Climate {
    /// Now, by the clock.
    pub fn now(mean: f64, speed: f64) -> Self {
        Self { mean, water: super::ORDINARY_WATER, today: day_of_year(), speed }
    }

    /// Whether it froze while the orchards were in flower: they give nothing for a year. Every
    /// year is an ordinary one so far, and none freezes that late where a fruit tree can live.
    pub fn bloom_froze(&self) -> bool {
        let mut days = (0..365).map(f64::from).filter(|day| month(*day) == FARMING.bloom_month);
        days.any(|day| temperature(self.mean, day) < FARMING.bloom_frost_below)
    }
}

impl Field {
    /// Whether a cell beside is of the same field.
    pub fn is_same_field(&self, other: &Self) -> bool {
        !self.is_left() && (self.crop, self.row_angle, self.farm) == (other.crop, other.row_angle, other.farm)
    }

    /// Given back to the grass. The row stays: this land remembers what it was worth.
    pub fn is_left(&self) -> bool {
        self.crop.is_none() && self.farm.is_none() && self.rotation.is_empty()
    }

    pub fn leave(&mut self) {
        (self.crop, self.farm, self.fenced, self.rotation) = (None, None, false, vec![]);
        self.start_again();
    }

    /// Nothing done and nothing grown yet, whatever was there.
    pub fn start_again(&mut self) {
        self.state = FieldState::Marked;
        (self.growth, self.care, self.waiting_days, self.age_days, self.eaten) = (0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// Let the last `days` go by, one after the other. `plant` is that of the field, nothing at
    /// rest. Two calls in a row give the same as one for the whole time.
    pub fn pass(&mut self, plant: Option<Plant>, climate: &Climate, days: f64) {
        let mut day = climate.today - days;
        while climate.today - day > 1e-9 {
            // The temperature changes at midnight.
            let next = (day.floor() + 1.0).min(climate.today);
            let temperature = temperature(climate.mean, day.floor());
            self.grow(plant, temperature, climate.water, (next - day) * climate.speed);
            day = next;
        }
    }

    fn grow(&mut self, plant: Option<Plant>, temperature: f64, water: f64, days: f64) {
        self.fertility = restore(self.fertility, plant.is_none(), days);
        match plant {
            None if temperature > FARMING.rest_above => {
                self.growth = (self.growth + days / FARMING.growth_days).min(1.0);
            }
            Some(Plant::Crop(crop)) if self.state == FieldState::Sown => {
                let Some(per_day) = growth_per_day(&crop.params, temperature, water) else {
                    (self.state, self.growth, self.waiting_days) = (FieldState::Frozen, 0.0, 0.0);
                    return;
                };
                let grown = self.growth + per_day * days;
                if grown < 1.0 - 1e-9 {
                    self.growth = grown;
                } else {
                    // What is left of the time once it is ripe.
                    let growing = if self.growth < 1.0 { (1.0 - self.growth) / per_day } else { 0.0 };
                    self.waiting_days += (days - growing).max(0.0);
                    self.growth = 1.0;
                }
            }
            Some(Plant::Orchard(_)) if self.state == FieldState::Sown => {
                self.age_days += days;
                self.waiting_days += days;
            }
            _ => {}
        }
    }
}
