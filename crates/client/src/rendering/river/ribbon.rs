//! River ribbons: turns Ymir's river graph into narrow strips of triangles that
//! follow the channel. Pure geometry — no ECS, no assets — so it is unit-tested.
//!
//! Every vertex knows its distance from the source (`s`) and its signed distance to
//! the axis (`d`), so the flow direction is right by construction and the bank stays
//! sharp whatever the size of the world.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use shared::rivers::RiverNetwork;

/// Ground covered beyond the water on each side, in metres (gravel, mud, wet grass).
const BANK_M: f32 = 12.0;
/// Cross-sections inserted between two Ymir points.
const SUBDIVISIONS: usize = 4;
/// Smoothing passes on the axis (removes the staircase of the erosion grid).
const AXIS_PASSES: usize = 4;
/// Smoothing passes on width, slope and tint: they must change slowly.
const PROFILE_PASSES: usize = 12;

/// Sideways wander of the axis, as a share of an Ymir cell. Below 0.5 the river stays
/// inside the cells the server flags as `River`.
const MEANDER: f32 = 0.35;

/// What the caller knows about the ground under a river point.
#[derive(Clone, Copy, Default)]
pub struct Ground {
    /// 0 = plain, 1 = torrent (from the slope).
    pub rapid: f32,
    /// -1 = dark peat water, 0 = clear, 1 = silty.
    pub tint: f32,
}

/// One cross-section of the river.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// Axis position, in world units.
    pub pos: Vec2,
    /// Half-width of the water, in metres.
    pub half_width: f32,
    pub rapid: f32,
    pub tint: f32,
}

/// Vertex data for one culling tile. Position in world units, the rest in metres.
#[derive(Default)]
pub struct RibbonTile {
    pub positions: Vec<[f32; 3]>,
    /// `(s, d)`: distance from the source, signed distance to the axis (right bank > 0).
    pub uvs: Vec<[f32; 2]>,
    /// `(half_width, bend, rapid, tint)`. Bend is positive when turning right.
    pub profiles: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

/// Half-width of the water in metres, by Strahler order.
fn half_width_m(order: u32) -> f32 {
    match order {
        0 | 1 => 1.8,
        2 => 2.8,
        3 => 4.5,
        4 => 7.0,
        5 => 10.0,
        6 => 15.0,
        _ => 21.0,
    }
}

/// Splits the graph into continuous rivers, from source to mouth. At a confluence the
/// strongest reach carries on; the others end on the axis of the river they join.
/// Tributaries come before the river they feed, so the larger one is drawn on top.
pub fn trace_rivers(
    net: &RiverNetwork,
    to_world: impl Fn([f32; 2]) -> Vec2,
    ground: impl Fn([f32; 2]) -> Ground,
) -> Vec<Vec<Section>> {
    let cell_size = to_world([1.0, 0.0]).distance(to_world([0.0, 0.0]));
    let segments = &net.segments;
    let count = segments.len();
    let mut inflows: Vec<Vec<usize>> = vec![Vec::new(); count];
    // (last segment of the river, axis point it flows into)
    let mut pending: Vec<(usize, Option<Vec2>)> = Vec::new();
    for (i, seg) in segments.iter().enumerate() {
        match seg.downstream.map(|d| d as usize) {
            Some(d) if d < count && d != i => inflows[d].push(i),
            _ => pending.push((i, None)),
        }
    }

    let mut rivers = Vec::new();
    while let Some((last, mouth)) = pending.pop() {
        // Climb the strongest inflow up to the source, then read downstream.
        let mut chain = vec![last];
        while let Some(&up) = inflows[chain[chain.len() - 1]]
            .iter()
            .max_by(|&&a, &&b| segments[a].avg_flow.total_cmp(&segments[b].avg_flow))
        {
            chain.push(up);
        }
        chain.reverse();

        let mut sections: Vec<Section> = Vec::new();
        let mut starts = Vec::with_capacity(chain.len());
        for &i in &chain {
            starts.push(sections.len());
            for &cell in &segments[i].points {
                let pos = to_world(cell);
                if sections
                    .last()
                    .is_some_and(|s| s.pos.distance_squared(pos) < 1.0)
                {
                    continue;
                }
                let g = ground(cell);
                sections.push(Section {
                    pos,
                    half_width: half_width_m(segments[i].strahler_order),
                    rapid: g.rapid,
                    tint: g.tint,
                });
            }
        }
        if let (Some(pos), Some(&end)) = (mouth, sections.last())
            && end.pos.distance_squared(pos) >= 1.0
        {
            sections.push(Section { pos, ..end });
        }
        if sections.len() < 2 {
            continue;
        }
        sections[0].half_width *= 0.4; // a spring, not a cut pipe
        smooth(&mut sections);
        meander(&mut sections, cell_size);

        for (&i, &start) in chain.iter().zip(&starts) {
            let main = inflows[i]
                .iter()
                .copied()
                .max_by(|&a, &b| segments[a].avg_flow.total_cmp(&segments[b].avg_flow));
            let joint = sections[start.min(sections.len() - 1)].pos;
            pending.extend(
                inflows[i]
                    .iter()
                    .filter(|&&t| Some(t) != main)
                    .map(|&t| (t, Some(joint))),
            );
        }
        rivers.push(resample(&sections));
    }
    rivers.reverse();
    rivers
}

/// Averages neighbours, both ends pinned. Keeps one section per input point, so a
/// tributary can look up where its confluence moved to.
fn smooth(sections: &mut [Section]) {
    for pass in 0..PROFILE_PASSES {
        let before = sections.to_vec();
        for (w, out) in before.windows(3).zip(&mut sections[1..]) {
            let mean = |f: fn(&Section) -> f32| (f(&w[0]) + 2.0 * f(&w[1]) + f(&w[2])) / 4.0;
            if pass < AXIS_PASSES {
                out.pos = (w[0].pos + 2.0 * w[1].pos + w[2].pos) / 4.0;
            }
            out.half_width = mean(|s| s.half_width);
            out.rapid = mean(|s| s.rapid);
            out.tint = mean(|s| s.tint);
        }
    }
}

/// Swings the axis from side to side, both ends pinned. Deterministic: the phase only
/// depends on where the river starts, so every client draws the same bends.
fn meander(sections: &mut [Section], cell_size: f32) {
    let axis: Vec<Vec2> = sections.iter().map(|s| s.pos).collect();
    let last = axis.len() - 1;
    let phase = (axis[0].x * 0.013 + axis[0].y * 0.027).rem_euclid(std::f32::consts::TAU);
    for i in 1..last {
        let t = i as f32;
        let swing = 0.65 * (t * 0.95 + phase).sin() + 0.35 * (t * 2.1 + phase * 3.0).sin();
        let fade = (i.min(last - i) as f32 / 3.0).min(1.0);
        let along = (axis[i + 1] - axis[i - 1]).normalize_or_zero();
        sections[i].pos += along.perp() * swing * fade * MEANDER * cell_size;
    }
}

/// Catmull-Rom through every section.
fn resample(sections: &[Section]) -> Vec<Section> {
    let last = sections.len() - 1;
    let mut out = Vec::with_capacity(last * SUBDIVISIONS + 1);
    for i in 0..last {
        let (a, b) = (&sections[i], &sections[i + 1]);
        let before = sections[i.saturating_sub(1)].pos;
        let after = sections[(i + 2).min(last)].pos;
        for k in 0..SUBDIVISIONS {
            let t = k as f32 / SUBDIVISIONS as f32;
            let (t2, t3) = (t * t, t * t * t);
            let pos = 0.5
                * (2.0 * a.pos
                    + (b.pos - before) * t
                    + (2.0 * before - 5.0 * a.pos + 4.0 * b.pos - after) * t2
                    + (3.0 * a.pos - before - 3.0 * b.pos + after) * t3);
            out.push(Section {
                pos,
                half_width: a.half_width.lerp(b.half_width, t),
                rapid: a.rapid.lerp(b.rapid, t),
                tint: a.tint.lerp(b.tint, t),
            });
        }
    }
    out.push(sections[last]);
    out
}

/// Curvature at each section, in 1/metre, positive when turning right.
fn curvatures(river: &[Section], metres_per_unit: f32) -> Vec<f32> {
    let mut out = vec![0.0; river.len()];
    for (i, w) in river.windows(3).enumerate() {
        let (into, out_of) = (w[1].pos - w[0].pos, w[2].pos - w[1].pos);
        let run = 0.5 * (into.length() + out_of.length()) * metres_per_unit;
        out[i + 1] = out_of.angle_to(into) / run.max(0.01);
    }
    out
}

/// Appends a river to the tiles it crosses.
pub fn extrude(
    river: &[Section],
    metres_per_unit: f32,
    tile_size: f32,
    tiles: &mut HashMap<IVec2, RibbonTile>,
) {
    let last = river.len() - 1;
    let bends = curvatures(river, metres_per_unit);
    let mut s = 0.0;
    let mut previous: Option<([[f32; 3]; 2], [[f32; 2]; 2], [f32; 4])> = None;
    let mut open: Option<(IVec2, u32)> = None; // tile being filled, index of its last pair

    for (i, section) in river.iter().enumerate() {
        let into = section.pos - river[i.saturating_sub(1)].pos;
        let out_of = river[(i + 1).min(last)].pos - section.pos;
        s += into.length() * metres_per_unit;
        let tangent = (into.normalize_or_zero() + out_of.normalize_or_zero()).normalize_or(Vec2::X);
        let right = Vec2::new(tangent.y, -tangent.x);

        // Inside a tight bend the strip must stop before the centre of the circle,
        // otherwise it folds over itself. Look at the neighbours too: the strip has to
        // narrow before the bend, not in it.
        let around = &bends[i.saturating_sub(SUBDIVISIONS)..=(i + SUBDIVISIONS).min(last)];
        let reach = section.half_width + BANK_M;
        let limit = |tightest: f32| reach.min(0.8 / tightest.max(1e-4));
        let on_right = limit(around.iter().copied().fold(0.0, f32::max));
        let on_left = limit(around.iter().map(|c| -c).fold(0.0, f32::max));

        let at = |d: f32| {
            (section.pos + right * d / metres_per_unit)
                .extend(0.0)
                .to_array()
        };
        let pair = (
            [at(on_right), at(-on_left)],
            [[s, on_right], [s, -on_left]],
            [
                section.half_width,
                (bends[i] * section.half_width * 4.0).clamp(-1.0, 1.0),
                section.rapid,
                section.tint,
            ],
        );

        if let Some(before) = previous {
            let key = (section.pos / tile_size).floor().as_ivec2();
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
    use shared::rivers::RiverSegment;

    fn segment(
        points: Vec<[f32; 2]>,
        order: u32,
        flow: f32,
        downstream: Option<u32>,
    ) -> RiverSegment {
        serde_json::from_value(serde_json::json!({
            "points": points, "strahler_order": order, "avg_flow": flow, "downstream": downstream,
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
                segment(line(10.0, 40, 20), 2, 30.0, Some(2)),
                segment(slant, 1, 5.0, Some(2)),
                segment(line(10.0, 20, 0), 3, 40.0, None),
            ],
        }
    }

    fn trace(net: &RiverNetwork) -> Vec<Vec<Section>> {
        trace_rivers(net, |p| Vec2::from(p) * 50.0, |_| Ground::default())
    }

    #[test]
    fn strongest_inflow_carries_on() {
        let rivers = trace(&network());
        assert_eq!(rivers.len(), 2);
        let trunk = &rivers[1];
        assert_eq!(trunk[0].pos, Vec2::new(500.0, 2000.0));
        assert_eq!(trunk.last().unwrap().pos, Vec2::new(500.0, 0.0));
        assert!(trunk[0].half_width < trunk.last().unwrap().half_width);
    }

    #[test]
    fn tributary_ends_on_the_trunk_axis() {
        let rivers = trace(&network());
        let end = rivers[0].last().unwrap().pos;
        let gap = rivers[1]
            .iter()
            .map(|s| s.pos.distance(end))
            .fold(f32::MAX, f32::min);
        assert!(gap < 1.0, "gap of {gap}");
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
    fn meander_stays_in_its_cell() {
        let straight = |x: f32| (x - 500.0).abs();
        let trunk = &trace(&network())[1];
        assert!(trunk.iter().all(|s| straight(s.pos.x) < 25.0));
        assert!(trunk.iter().any(|s| straight(s.pos.x) > 8.0));
    }

    #[test]
    fn tight_bends_do_not_fold() {
        // The tightest U-turns the erosion grid can write, on the widest river.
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
            segments: vec![segment(points, 7, 1.0, None)],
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
}
