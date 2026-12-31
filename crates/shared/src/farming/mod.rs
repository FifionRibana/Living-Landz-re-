//! How the fields and the orchards grow, what they give and what they cost. See
//! `docs/champs/regles.md`. Everything is counted on the time gone by: no counter runs.

mod catalogue;
mod field;
mod ground;
mod growth;
mod settings;
mod soil;
mod works;

#[cfg(test)]
mod tests;

pub use catalogue::*;
pub use field::*;
pub use ground::*;
pub use growth::*;
pub use settings::*;
pub use soil::*;
pub use works::*;
