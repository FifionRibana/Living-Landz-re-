//! The rules of the people: what they are born with, what they learn, how they work,
//! what they need and how they feel.
//! Pure functions, without the engine nor the database. Time is in real hours.

mod catalogue;
mod condition;
mod domain;
mod needs;
mod practice;
pub mod settings;
mod stats;
mod work;

pub use catalogue::*;
pub use condition::*;
pub use domain::*;
pub use needs::*;
pub use practice::*;
pub use stats::*;
pub use work::*;

#[cfg(test)]
mod tests;
