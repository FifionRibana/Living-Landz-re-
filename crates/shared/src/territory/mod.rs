//! Where one may build, and what it costs to be away from the streets and the market. The client
//! foretells with these rules, the server decides with the same ones.

mod placement;
mod settings;
#[cfg(test)]
mod tests;

pub use placement::*;
pub use settings::*;
