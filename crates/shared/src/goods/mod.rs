//! What goods are worth and how they are kept. See `docs/qualite/regles.md`.
//! Quality and freshness go from 0 to 100, 50 being the norm.

mod piles;
mod settings;

pub use piles::*;
pub use settings::*;

/// Five stars, by halves.
pub fn stars(quality: f32) -> f32 {
    (quality / 10.0).round_ties_even() / 2.0
}
