//! How many wild animals the land carries, and how their number changes. See
//! `docs/betes/regles.md`. A zone where nobody looks is only a number for each species, brought
//! up to date in whole days when it opens: nothing runs for it.

mod catalogue;
mod population;
mod settings;
mod zone;

#[cfg(test)]
mod tests;

pub use catalogue::*;
pub use population::*;
pub use settings::*;
pub use zone::*;
