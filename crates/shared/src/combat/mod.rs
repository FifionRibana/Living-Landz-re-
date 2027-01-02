//! The engine of every fight between people or against beasts. See `docs/combat/regles.md`.
//! It knows neither the database nor the clock: it goes on until it needs a choice, asks for it,
//! and waits. The same seed and the same choices give the same fight.

mod fight;
mod fighter;
mod groups;
mod habits;
mod log;
mod rules;
mod settings;
mod wounds;

#[cfg(test)]
mod battles;
#[cfg(test)]
mod tests;

pub use fight::*;
pub use fighter::*;
pub use groups::*;
pub use log::*;
pub use rules::*;
pub use settings::*;
pub use wounds::*;
