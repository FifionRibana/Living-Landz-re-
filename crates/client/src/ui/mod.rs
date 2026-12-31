pub mod components;
pub mod debug;
#[allow(dead_code)] // until every screen of the new interface exists
pub mod fabric;
pub mod minimap;
mod plugin;
pub mod resources;
pub mod screens;
#[cfg(any(test, feature = "showcase"))]
pub mod sample;
#[cfg(feature = "showcase")]
pub mod showcase;
pub mod systems;
pub mod text;
#[allow(dead_code)] // until every screen of the new interface exists
pub mod theme;
#[allow(dead_code, unused_imports)] // until every screen of the new interface exists
pub mod widgets;

pub use plugin::UiPlugin;
