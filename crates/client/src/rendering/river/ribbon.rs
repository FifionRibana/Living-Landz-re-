//! Ribbons: turns the courses traced by [`shared::river_course`] into narrow
//! strips of triangles. Pure geometry — no ECS, no assets — so it is unit-tested.
//!
//! Every vertex knows its distance from the source (`s`) and its signed distance to
//! the axis (`d`), so the flow direction is right by construction and the bank stays
//! sharp whatever the size of the world.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use shared::river_course::{SUBDIVISIONS, Section};

/// Ground covered beyond the water on each side, in metres (gravel, mud, wet grass).
const BANK_M: f32 = 12.0;
/// Vertex data for one culling tile. Position in world units, the rest in metres.
#[derive(Default)]
pub struct RibbonTile {
    pub positions: Vec<[f32; 3]>,
    /// `(s, d)`: distance from the source, signed distance to the axis (right bank > 0).
    pub uvs: Vec<[f32; 2]>,
    /// What the shader reads. River: `(half_width, bend, rapid, tint)`, bend positive when
    /// turning right. Cliff: `(height, facing, scree, rock)`.
    pub profiles: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

/// Curvature at each point, in 1/metre, positive when turning right.
fn curvatures(points: &[Vec2], metres_per_unit: f32) -> Vec<f32> {
    let mut out = vec![0.0; points.len()];
    for (i, w) in points.windows(3).enumerate() {
        let (into, out_of) = (w[1] - w[0], w[2] - w[1]);
        let run = 0.5 * (into.length() + out_of.length()) * metres_per_unit;
        out[i + 1] = out_of.angle_to(into) / run.max(0.01);
    }
    out
}

/// Mean curvature over a full width on each side: the deep side of the bed must not
/// jump from bank to bank with every kink of the axis.
fn mean_bend(river: &[Section], bends: &[f32], i: usize) -> f32 {
    let step = river[i.saturating_sub(1)].pos.distance(river[(i + 1).min(river.len() - 1)].pos) / 2.0;
    let reach = (2.0 * river[i].half_width / step.max(1.0)) as usize + SUBDIVISIONS;
    let around = &bends[i.saturating_sub(reach)..=(i + reach).min(bends.len() - 1)];
    around.iter().sum::<f32>() / around.len() as f32
}

/// Appends a river to the tiles it crosses.
pub fn extrude(
    river: &[Section],
    metres_per_unit: f32,
    tile_size: f32,
    tiles: &mut HashMap<IVec2, RibbonTile>,
) {
    let axis: Vec<Vec2> = river.iter().map(|section| section.pos).collect();
    strip(&axis, metres_per_unit, tile_size, tiles, |i, bends| {
        let section = &river[i];
        let half_width = section.half_width * metres_per_unit;
        let bend = (mean_bend(river, bends, i) * half_width * 4.0).clamp(-1.0, 1.0);
        ([half_width + BANK_M; 2], [half_width, bend, section.rapid, section.tint])
    });
}

/// Appends a strip that follows a line to the tiles it crosses. `profile` gives, at each
/// point, the reach to the right and to the left in metres, and what the shader reads.
pub fn strip(
    line: &[Vec2],
    metres_per_unit: f32,
    tile_size: f32,
    tiles: &mut HashMap<IVec2, RibbonTile>,
    profile: impl Fn(usize, &[f32]) -> ([f32; 2], [f32; 4]),
) {
    let last = line.len() - 1;
    let bends = curvatures(line, metres_per_unit);
    let mut s = 0.0;
    let mut previous: Option<([[f32; 3]; 2], [[f32; 2]; 2], [f32; 4])> = None;
    let mut open: Option<(IVec2, u32)> = None; // tile being filled, index of its last pair

    for (i, pos) in line.iter().enumerate() {
        let into = pos - line[i.saturating_sub(1)];
        let out_of = line[(i + 1).min(last)] - pos;
        s += into.length() * metres_per_unit;
        let tangent = (into.normalize_or_zero() + out_of.normalize_or_zero()).normalize_or(Vec2::X);
        let right = Vec2::new(tangent.y, -tangent.x);

        // Inside a tight bend the strip must stop before the centre of the circle,
        // otherwise it folds over itself. Look at the neighbours too: the strip has to
        // narrow before the bend, not in it.
        let around = &bends[i.saturating_sub(SUBDIVISIONS)..=(i + SUBDIVISIONS).min(last)];
        let ([reach_right, reach_left], values) = profile(i, &bends);
        let limit = |tightest: f32| 0.8 / tightest.max(1e-4);
        let on_right = reach_right.min(limit(around.iter().copied().fold(0.0, f32::max)));
        let on_left = reach_left.min(limit(around.iter().map(|c| -c).fold(0.0, f32::max)));

        let at = |d: f32| (pos + right * d / metres_per_unit).extend(0.0).to_array();
        let pair = (
            [at(on_right), at(-on_left)],
            [[s, on_right], [s, -on_left]],
            values,
        );

        if let Some(before) = previous {
            let key = (pos / tile_size).floor().as_ivec2();
            let tile = tiles.entry(key).or_default();
            let push = |tile: &mut RibbonTile, p: ([[f32; 3]; 2], [[f32; 2]; 2], [f32; 4])| {
                let first = tile.positions.len() as u32;
                tile.positions.extend(p.0);
                tile.uvs.extend(p.1);
                tile.profiles.extend([p.2; 2]);
                first
            };
            // Entering a tile: repeat the previous cross-section so there is no gap.
            let a = match open {
                Some((tile_key, index)) if tile_key == key => index,
                _ => push(tile, before),
            };
            let b = push(tile, pair);
            tile.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
            open = Some((key, b));
        }
        previous = Some(pair);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::river_course::{Ground, trace_rivers};
    use shared::rivers::{RiverNetwork, RiverSegment};

    fn segment(
        points: Vec<[f32; 2]>,
        width: f32,
        flow: f32,
        downstream: Option<u32>,
    ) -> RiverSegment {
        serde_json::from_value(serde_json::json!({
            "points": points, "width_m": width, "avg_flow": flow, "downstream": downstream,
        }))
        .unwrap()
    }

    /// Two streams meeting in a trunk that runs south. 1 cell = 50 units.
    fn network() -> RiverNetwork {
        let line =
            |x: f32, y0: i32, y1: i32| (y1..=y0).rev().map(|y| [x, y as f32]).collect::<Vec<_>>();
        let slant = (0..=10)
            .map(|k| [20.0 - k as f32, 30.0 - k as f32])
            .collect();
        RiverNetwork {
            coordinate_space: String::new(),
            segments: vec![
                segment(line(10.0, 40, 20), 12.0, 30.0, Some(2)),
                segment(slant, 0.0, 5.0, Some(2)),
                segment(line(10.0, 20, 0), 20.0, 40.0, None),
            ],
        }
    }

    fn trace(net: &RiverNetwork) -> Vec<Vec<Section>> {
        trace_rivers(net, |p| Vec2::from(p) * 50.0, |_| Ground::default())
    }

    #[test]
    fn right_bank_is_positive_and_s_grows() {
        let mut tiles = HashMap::default();
        extrude(&trace(&network())[1], 1.0, 1.0e9, &mut tiles);
        let tile = tiles.values().next().unwrap();
        // Flowing south (y down the map), the right bank is to the west (smaller x).
        for (p, uv) in tile.positions.chunks(2).zip(tile.uvs.chunks(2)) {
            assert!(uv[0][1] > 0.0 && uv[1][1] < 0.0);
            assert!(p[0][0] < p[1][0]);
        }
        let s: Vec<f32> = tile.uvs.iter().step_by(2).map(|uv| uv[0]).collect();
        assert!(s.windows(2).all(|w| w[1] > w[0]));
        assert!((2000.0..2300.0).contains(s.last().unwrap()));
    }

    #[test]
    fn tight_bends_do_not_fold() {
        // The tightest U-turns the erosion grid can write.
        let points = [
            [0, 0],
            [0, 1],
            [0, 2],
            [1, 3],
            [2, 2],
            [2, 1],
            [3, 0],
            [4, 1],
            [4, 2],
            [4, 3],
        ]
        .map(|p: [i32; 2]| p.map(|v| v as f32))
        .to_vec();
        let net = RiverNetwork {
            coordinate_space: String::new(),
            segments: vec![segment(points, 42.0, 1.0, None)],
        };
        let mut tiles = HashMap::default();
        extrude(&trace(&net)[0], 1.0, 1.0e9, &mut tiles);
        let tile = tiles.values().next().unwrap();
        let area = |a: usize, b: usize, c: usize| {
            let p = |i: usize| Vec2::new(tile.positions[i][0], tile.positions[i][1]);
            (p(b) - p(a)).perp_dot(p(c) - p(a))
        };
        let areas: Vec<f32> = tile
            .indices
            .chunks(3)
            .map(|t| area(t[0] as usize, t[1] as usize, t[2] as usize))
            .collect();
        assert!(areas.iter().all(|a| *a > -1.0e-2), "{areas:?}");
    }

    #[test]
    fn tiles_share_their_edge() {
        let mut tiles = HashMap::default();
        extrude(&trace(&network())[1], 1.0, 700.0, &mut tiles);
        assert!(tiles.len() > 1);
        let quads: usize = tiles.values().map(|t| t.indices.len() / 6).sum();
        assert_eq!(quads, trace(&network())[1].len() - 1);
    }

    /// Ymir's widest rivers cover several cells: the staircase of the erosion grid
    /// must not pinch the water.
    #[test]
    fn wide_rivers_keep_their_width() {
        let (mut p, mut points) = ([0, 0], vec![[0.0, 0.0]]);
        for i in 0..60 {
            p = if i < 30 { [p[0] + 1, p[1] + i % 2] } else { [p[0] + i % 2, p[1] + 1] };
            points.push(p.map(|v| v as f32));
        }
        let net = RiverNetwork {
            coordinate_space: String::new(),
            segments: vec![segment(points, 540.0, 1.0, None)],
        };
        let mut tiles = HashMap::default();
        extrude(&trace(&net)[0], 1.0, 1.0e9, &mut tiles);
        let tile = tiles.values().next().unwrap();
        let pinched = tile.uvs.iter().zip(&tile.profiles).filter(|(uv, p)| uv[1].abs() < p[0]).count();
        assert_eq!(pinched, 0);
    }
}
