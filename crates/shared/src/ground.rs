//! What the houses and the trees share: the ground in metres, and numbers drawn from keys.

use bevy::prelude::*;

use crate::constants::METRES_PER_UNIT;

/// From an offset in world units to metres on the ground, and back.
pub fn to_ground(world: Vec2) -> Vec2 {
    let (across, down) = (world.x, -2.0 * world.y);
    Vec2::new(down + across, down - across) / 2.0 * METRES_PER_UNIT
}

pub fn to_world(ground: Vec2) -> Vec2 {
    Vec2::new(ground.x - ground.y, -(ground.x + ground.y) / 2.0) / METRES_PER_UNIT
}

/// A number from 0 to 1, the same on every machine: the sequence of a library generator
/// may change from one version to the next.
pub fn chance(keys: &[i64]) -> f32 {
    let mut h: u64 = 0xcbf29ce484222325;
    for key in keys {
        h ^= *key as u64;
        h = h.wrapping_mul(0x100000001b3);
        h ^= h >> 32;
    }
    h = h.wrapping_mul(0x9E3779B97F4A7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    (((h ^ (h >> 32)) & 0xffff_ffff) as f64 / 4294967296.0) as f32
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
