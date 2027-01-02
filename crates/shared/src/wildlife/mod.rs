//! How many wild animals the land carries, and how their number changes. See
//! `docs/betes/regles.md`. A zone where nobody looks is only a number for each species, brought
//! up to date in whole days when it opens: nothing runs for it. Awake, its animals walk in herds,
//! one decision for each cell.

mod catalogue;
mod deeds;
mod herd;
mod look;
mod moon;
mod population;
mod settings;
mod sight;
mod walk;
mod zone;

#[cfg(test)]
mod tests;

pub use catalogue::*;
pub use deeds::*;
pub use herd::*;
pub use look::*;
pub use moon::*;
pub use population::*;
pub use settings::*;
pub use sight::*;
pub use walk::*;
pub use zone::*;
