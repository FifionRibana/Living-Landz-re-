//! Fine distance to a shore, one small grid per chunk. The maps of the whole world
//! have one point every 200 units, too coarse for a beach of a few metres.

use bevy::prelude::Vec2;
use shared::{TerrainChunkSdfData, constants};

/// Points along each side of a chunk, both edges included: two neighbours share theirs,
/// so no seam shows.
const POINTS: i32 = 64;

/// Signed distance to where `land` crosses 0, in world units, positive on land.
/// `land` gives the value at the centre of a map cell of `cell` units.
pub fn shore_distance(
    land: impl Fn(i32, i32) -> f32,
    cell: Vec2,
    origin: Vec2,
) -> TerrainChunkSdfData {
    let reach = constants::SHORE_REACH;
    let step = constants::CHUNK_SIZE / (POINTS - 1) as f32;
    let margin = (reach / step.min_element()).ceil() as i32;
    let side = (POINTS + 2 * margin) as usize;
    let at = |i: usize| Vec2::new((i % side) as f32, (i / side) as f32) - margin as f32;
    let values: Vec<f32> = (0..side * side)
        .map(|i| smooth(&land, (origin + at(i) * step) / cell - 0.5))
        .collect();

    // The shore crosses each square of the grid in one or two straight lines.
    let mut shore: Vec<[Vec2; 2]> = Vec::new();
    for i in (0..side * (side - 1)).filter(|i| i % side != side - 1) {
        let corners = [i, i + 1, i + 1 + side, i + side];
        let mut points = Vec::with_capacity(4);
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let (va, vb) = (values[a], values[b]);
            if (va > 0.0) != (vb > 0.0) {
                points.push(at(a).lerp(at(b), va / (va - vb)) * step);
            }
        }
        shore.extend(points.chunks_exact(2).map(|p| [p[0], p[1]]));
    }

    let mut sdf = TerrainChunkSdfData::new(POINTS as u8);
    for (k, out) in sdf.values.iter_mut().enumerate() {
        let (x, y) = (k as i32 % POINTS, k as i32 / POINTS);
        let p = Vec2::new(x as f32, y as f32) * step;
        let nearest = shore.iter().map(|s| to_segment(p, s)).fold(reach, f32::min);
        let value = values[((y + margin) * side as i32 + x + margin) as usize];
        let signed = if value > 0.0 { nearest } else { -nearest };
        *out = ((signed / reach + 1.0) * 0.5 * 255.0).round() as u8;
    }
    sdf
}

/// Quadratic B-spline over the 9 cells around `p`: a rounded shore, where straight
/// interpolation would show the cells. A lone cell keeps its place.
fn smooth(land: impl Fn(i32, i32) -> f32, p: Vec2) -> f32 {
    let centre = p.round();
    let f = p - centre;
    let weights = |f: f32| {
        [
            0.5 * (0.5 - f).powi(2),
            0.75 - f * f,
            0.5 * (0.5 + f).powi(2),
        ]
    };
    let (wx, wy) = (weights(f.x), weights(f.y));
    let mut sum = 0.0;
    for (j, wy) in wy.iter().enumerate() {
        for (i, wx) in wx.iter().enumerate() {
            sum += wx
                * wy
                * land(
                    centre.x as i32 + i as i32 - 1,
                    centre.y as i32 + j as i32 - 1,
                );
        }
    }
    sum
}

fn to_segment(p: Vec2, [a, b]: &[Vec2; 2]) -> f32 {
    let ab = *b - *a;
    let t = ((p - *a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(*a + ab * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Vec2 = Vec2::splat(48.8);

    fn distance(sdf: &TerrainChunkSdfData, x: usize, y: usize) -> f32 {
        (sdf.values[y * POINTS as usize + x] as f32 / 127.5 - 1.0) * constants::SHORE_REACH
    }

    #[test]
    fn straight_coast_is_measured_in_units() {
        // Land from cell 10 on: the shore is halfway, at the edge of the cell.
        let sdf = shore_distance(|x, _| if x >= 10 { 1.0 } else { -1.0 }, CELL, Vec2::ZERO);
        let step = constants::CHUNK_SIZE.x / 63.0;
        for x in [31, 33, 35, 38] {
            let expected = x as f32 * step - 488.0;
            assert!((distance(&sdf, x, 20) - expected).abs() < 2.0, "{x}");
        }
        assert_eq!(sdf.values[0], 0);
        assert_eq!(sdf.values[63], 255);
    }

    #[test]
    fn neighbours_share_their_edge() {
        let land = |x: i32, y: i32| ((x * 7 + y * 13) % 5) as f32 - 2.0;
        let left = shore_distance(land, CELL, Vec2::ZERO);
        let right = shore_distance(land, CELL, Vec2::new(constants::CHUNK_SIZE.x, 0.0));
        for y in 0..64 {
            assert!(left.values[y * 64 + 63].abs_diff(right.values[y * 64]) <= 1);
        }
    }

    #[test]
    fn a_pond_of_one_cell_stays() {
        let sdf = shore_distance(
            |x, y| if (x, y) == (9, 7) { -1.0 } else { 1.0 },
            CELL,
            Vec2::ZERO,
        );
        assert!(sdf.values.iter().any(|v| *v < 128));
    }
}
