//! The course of each river: Ymir's river graph turned into smooth, continuous lines.
//!
//! Shared so that the cells the server flags as `River` lie under the water the client
//! draws. Both must call [`trace_rivers`] with the same `to_world`.

use bevy::math::{FloatExt, Vec2};

use crate::rivers::RiverNetwork;

/// Cross-sections inserted between two Ymir points.
pub const SUBDIVISIONS: usize = 4;
/// Smoothing passes on the axis (removes the staircase of the erosion grid). Rivers
/// wider than an Ymir cell get more: see [`axis_passes`].
const AXIS_PASSES: usize = 4;
/// Smoothing passes on width, slope and tint: they must change slowly.
const PROFILE_PASSES: usize = 12;

/// Sideways wander of the axis, as a share of an Ymir cell.
const MEANDER: f32 = 0.35;

/// Narrowest river drawn, in world units: below, it would vanish when zoomed out.
const MIN_WIDTH: f32 = 8.0;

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
    /// Half-width of the water, in world units.
    pub half_width: f32,
    pub rapid: f32,
    pub tint: f32,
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
                    half_width: 0.5 * segments[i].width_m.max(MIN_WIDTH),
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
        smooth(&mut sections, cell_size);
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
        if mouth.is_none() {
            // Run under the sea or the lake, so that the cut end never shows.
            let [.., before, end] = sections[..] else { unreachable!() };
            let ahead = (end.pos - before.pos).normalize_or_zero();
            sections.push(Section { pos: end.pos + ahead * end.half_width, ..end });
        }
        rivers.push(resample(&sections));
    }
    rivers.reverse();
    rivers
}

/// Averages neighbours, both ends pinned. Keeps one section per input point, so a
/// tributary can look up where its confluence moved to.
fn smooth(sections: &mut [Section], cell_size: f32) {
    let passes: Vec<usize> = sections.iter().map(|s| axis_passes(s, cell_size)).collect();
    let most = passes.iter().copied().fold(PROFILE_PASSES, usize::max);
    for pass in 0..most {
        let before = sections.to_vec();
        for ((w, out), passes) in before.windows(3).zip(&mut sections[1..]).zip(&passes[1..]) {
            let mean = |f: fn(&Section) -> f32| (f(&w[0]) + 2.0 * f(&w[1]) + f(&w[2])) / 4.0;
            if pass < *passes {
                out.pos = (w[0].pos + 2.0 * w[1].pos + w[2].pos) / 4.0;
            }
            if pass >= PROFILE_PASSES {
                continue;
            }
            out.half_width = mean(|s| s.half_width);
            out.rapid = mean(|s| s.rapid);
            out.tint = mean(|s| s.tint);
        }
    }
}

/// A river cannot turn tighter than its own width: the wider, the smoother.
fn axis_passes(section: &Section, cell_size: f32) -> usize {
    AXIS_PASSES + (4.0 * (section.half_width / cell_size).powi(2)) as usize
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
        let calm = (0.3 * cell_size / sections[i].half_width).min(1.0); // wide rivers swing less
        sections[i].pos += along.perp() * swing * fade * calm * MEANDER * cell_size;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rivers::RiverSegment;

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
    fn strongest_inflow_carries_on() {
        let rivers = trace(&network());
        assert_eq!(rivers.len(), 2);
        let trunk = &rivers[1];
        assert_eq!(trunk[0].pos, Vec2::new(500.0, 2000.0));
        // Ends a half-width past the shore, under the water it flows into.
        assert!(trunk.last().unwrap().pos.distance(Vec2::new(500.0, -10.0)) < 1.0);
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
    fn meander_stays_in_its_cell() {
        let straight = |x: f32| (x - 500.0).abs();
        let trunk = &trace(&network())[1];
        assert!(trunk.iter().all(|s| straight(s.pos.x) < 25.0));
        assert!(trunk.iter().any(|s| straight(s.pos.x) > 8.0));
    }
}
