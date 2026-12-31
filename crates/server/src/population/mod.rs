mod crisis;
mod families;
mod life;
mod stores;
mod systems;

pub(crate) use life::{OpenDomain, open_domain};
pub use systems::{PopulationSystem, start_population_tick};
