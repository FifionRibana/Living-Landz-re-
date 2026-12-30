use bevy::prelude::*;

pub const HEX_SIZE: f32 = 36.0; // total width = 2 * size = 2 * 36px = 72px
pub const HEX_RATIO: Vec2 = Vec2::new(1.0, 0.866); // isometric ratio (√3/2)

/// Scale of what is drawn to size: a cell is about 45 m from its centre to the next one,
/// 40.5 m between two columns. Only the houses follow it so far.
pub const METRES_PER_UNIT: f32 = 0.75;

pub const CHUNK_SIZE: Vec2 = Vec2::new(900., 756.);

/// The distance to the shore kept for each chunk stops here, in world units.
pub const SHORE_REACH: f32 = 75.0;

/// Normalized height threshold below which terrain is considered water.
/// Ocean = exactly 0 in the enriched heightmap (masked by binary map).
/// Land = any value > 0. No margin needed.
pub const WATER_HEIGHT_THRESHOLD: f32 = 0.0;