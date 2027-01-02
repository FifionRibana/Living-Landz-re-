//! What the houses and the trees share: the ground in metres, and numbers drawn from keys.

use bevy::prelude::*;

use crate::constants::{CHUNK_SIZE, METRES_PER_UNIT};
use crate::{TerrainChunkId, TerrainChunkSdfData};

/// From an offset in world units to metres on the ground, and back.
pub fn to_ground(world: Vec2) -> Vec2 {
    let (across, down) = (world.x, -2.0 * world.y);
    Vec2::new(down + across, down - across) / 2.0 * METRES_PER_UNIT
}

pub fn to_world(ground: Vec2) -> Vec2 {
    Vec2::new(ground.x - ground.y, -(ground.x + ground.y) / 2.0) / METRES_PER_UNIT
}

/// Whether a point of a chunk, or just past it, is in the sea or in a lake, or at the very
/// edge: 7 units, half the step of the grid. `shores` are the distances sent with the chunk.
pub fn in_water(shores: &[TerrainChunkSdfData], chunk: &TerrainChunkId, pos: Vec2) -> bool {
    let origin = Vec2::new(chunk.x as f32, chunk.y as f32) * CHUNK_SIZE;
    let uv = ((pos - origin) / CHUNK_SIZE).clamp(Vec2::ZERO, Vec2::ONE);
    shores.iter().any(|sdf| {
        let points = sdf.resolution as usize;
        let p = (uv * (points - 1) as f32).round();
        sdf.values[p.y as usize * points + p.x as usize] < 140
    })
}

/// A number from 0 to 1, the same on every machine: the sequence of a library generator
/// may change from one version to the next.
pub fn chance(keys: &[i64]) -> f32 {
    draw(keys) as f32
}

/// The same number with all its digits, for what must equal the reference to the last one.
pub fn draw(keys: &[i64]) -> f64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for key in keys {
        h ^= *key as u64;
        h = h.wrapping_mul(0x100000001b3);
        h ^= h >> 32;
    }
    h = h.wrapping_mul(0x9E3779B97F4A7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    ((h ^ (h >> 32)) & 0xffff_ffff) as f64 / 4294967296.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_and_world_match() {
        let p = Vec2::new(12.0, -7.0);
        assert!(to_ground(to_world(p)).distance(p) < 1e-4);
    }

    #[test]
    fn chance_matches_the_reference() {
        // alea(...) in docs/maisons/reference/rangement.py
        for (keys, expected) in CASES {
            assert!((chance(keys) - expected).abs() < 1e-6, "{keys:?}");
        }
    }

    const CASES: [(&[i64], f32); 5] = [
        (&[0], 0.49815323),
        (&[7], 0.70805968),
        (&[-3, 5, 20], 0.94283448),
        (&[123456789, -1, 9], 0.05365146),
        (&[1099511627776, 0, 3, 1], 0.84152028),
    ];
}
