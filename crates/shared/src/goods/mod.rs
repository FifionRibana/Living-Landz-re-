//! What goods are worth and how they are kept. See `docs/qualite/regles.md`.
//! Quality and freshness go from 0 to 100, 50 being the norm.

mod keeping;
mod making;
mod piles;
mod settings;
mod tools;
mod upkeep;
mod using;

#[cfg(test)]
mod tests;

pub use keeping::*;
pub use making::*;
pub use piles::*;
pub use settings::*;
pub use tools::*;
pub use upkeep::*;
pub use using::*;

/// Five stars, by halves.
pub fn stars(quality: f32) -> f32 {
    (quality / 10.0).round_ties_even() / 2.0
}
