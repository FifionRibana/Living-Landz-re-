mod crisis;
mod families;
mod life;
mod stores;
mod systems;

pub use stores::take_parts;
pub(crate) use life::{OpenDomain, open_domain};
pub use systems::{PopulationSystem, start_population_tick};
