//! The rules of the people: what they are born with, what they learn, how they work,
//! what they need, how they feel and what it leaves in them.
//! Pure functions, without the engine nor the database. Time is in real hours.

mod catalogue;
mod causes;
mod character;
mod condition;
mod domain;
mod family;
mod needs;
mod practice;
pub mod settings;
mod stats;
mod work;

pub use catalogue::*;
pub use causes::*;
pub use character::*;
pub use condition::*;
pub use domain::*;
pub use family::*;
pub use needs::*;
pub use practice::*;
pub use stats::*;
pub use work::*;

#[cfg(test)]
mod tests;
