//! Where one may build, and what it costs to be away from the streets and the market. The client
//! foretells with these rules, the server decides with the same ones.

mod expansion;
mod keeping;
mod placement;
mod rank;
mod settings;
#[cfg(test)]
mod tests;

pub use expansion::*;
pub use keeping::*;
pub use placement::*;
pub use rank::*;
pub use settings::*;
