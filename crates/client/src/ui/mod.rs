pub mod carousel;
pub mod components;
pub mod debug;
#[allow(dead_code)] // until every screen of the new interface exists
pub mod fabric;
pub mod frosted_glass;
pub mod minimap;
mod plugin;
pub mod resources;
#[cfg(feature = "showcase")]
pub mod showcase;
pub mod systems;
#[allow(dead_code)] // until every screen of the new interface exists
pub mod text;
#[allow(dead_code)] // until every screen of the new interface exists
pub mod theme;
#[allow(dead_code, unused_imports)] // until every screen of the new interface exists
pub mod widgets;

pub use plugin::UiPlugin;
