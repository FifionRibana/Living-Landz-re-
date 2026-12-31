pub mod components;
pub mod debug;
pub mod fields;
#[cfg(feature = "showcase")]
pub mod fields_showcase;
pub mod materials;
mod plugin;
pub mod systems;
pub mod ymir_cliffs;
pub mod ymir_rivers;

pub use plugin::TerrainPlugin;
// NOTE: debug module disabled
