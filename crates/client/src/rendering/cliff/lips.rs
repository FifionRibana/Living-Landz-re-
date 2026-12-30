//! Finds the cliffs in the heights. Every [`FALL`] metres of a steep slope make one cliff,
//! whose lip is the contour line at that height: a high slope becomes a stack of walls.
//! Pure geometry, unit-tested.

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;

/// Height of one cliff, in metres.
pub const FALL: f32 = 60.0;
/// A cliff has to reach this slope somewhere...
pub const STEEP_DEG: f32 = 35.0;
/// ...and stops where the slope falls below this one, so that it isn't cut into pieces.
const END_DEG: f32 = 32.0;
/// Shorter lips are not drawn, in map cells.
const SHORTEST: usize = 3;

/// A lip in map cells. The low ground is on its right.
pub struct Lip {
    pub points: Vec<Vec2>,
    pub height: f32,
}

/// `[x, y, 0]` lies between a point of the grid and the next one in x, `[x, y, 1]` in y.
type Edge = [u32; 3];

/// Heights of a grid, in metres, `cell` metres between two points.
pub struct Heights<'a> {
    pub width: usize,
    pub height: usize,
    pub cell: f32,
    pub at: &'a dyn Fn(usize) -> f32,
}

impl Heights<'_> {
    /// Tangent of the slope of the square whose first corner is the point `(x, y)`.
    pub fn slope(&self, x: usize, y: usize) -> f32 {
        let i = y * self.width + x;
        let (a, b) = ((self.at)(i), (self.at)(i + 1));
        let (d, c) = ((self.at)(i + self.width), (self.at)(i + self.width + 1));
        Vec2::new(b + c - a - d, c + d - a - b).length() / (2.0 * self.cell)
    }

    /// Mean of a point and its eight neighbours: takes the staircase out of the contours.
    fn smooth(&self, x: u32, y: u32) -> f32 {
        let mut sum = 0.0;
        for dy in [-1, 0, 1] {
            for dx in [-1, 0, 1] {
                let x = x.saturating_add_signed(dx).min(self.width as u32 - 1) as usize;
                let y = y.saturating_add_signed(dy).min(self.height as u32 - 1) as usize;
                sum += (self.at)(y * self.width + x);
            }
        }
        sum / 9.0
    }

    /// Every lip above the sea, the highest first.
    pub fn lips(&self) -> Vec<Lip> {
        let (steep, end) = (STEEP_DEG.to_radians().tan(), END_DEG.to_radians().tan());
        // For each level, where the contour goes from an edge, and whether it is steep there.
        let mut levels: HashMap<i32, HashMap<Edge, (Edge, bool)>> = HashMap::default();
        for y in 0..self.height - 1 {
            for x in 0..self.width - 1 {
                let slope = self.slope(x, y);
                if slope < end {
                    continue;
                }
                let (x, y) = (x as u32, y as u32);
                let corners = [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1]].map(|[x, y]| self.smooth(x, y));
                let edges = [[x, y, 0], [x + 1, y, 1], [x, y + 1, 0], [x, y, 1]];
                let low = corners.iter().copied().fold(f32::MAX, f32::min).max(0.0);
                let high = corners.iter().copied().fold(f32::MIN, f32::max);
                for level in (low / FALL).ceil() as i32..=(high / FALL).floor() as i32 {
                    let above = corners.map(|h| h > level as f32 * FALL);
                    // Going round the square, the contour enters where the ground goes down
                    // and leaves by the last place where it went up: high ground on its left.
                    for i in (0..4).filter(|&i| above[i] && !above[(i + 1) % 4]) {
                        let up = (1..4).map(|k| (i + 4 - k) % 4).find(|&j| !above[j] && above[(j + 1) % 4]);
                        if let Some(j) = up {
                            levels.entry(level).or_default().insert(edges[i], (edges[j], slope >= steep));
                        }
                    }
                }
            }
        }

        let mut levels: Vec<_> = levels.into_iter().filter(|(level, _)| *level > 0).collect();
        levels.sort_unstable_by_key(|(level, _)| -level);
        levels.into_iter().flat_map(|(level, next)| self.chain(level as f32 * FALL, next)).collect()
    }

    /// Joins the pieces of one contour, end to end.
    fn chain(&self, level: f32, mut next: HashMap<Edge, (Edge, bool)>) -> Vec<Lip> {
        let reached: HashSet<Edge> = next.values().map(|(edge, _)| *edge).collect();
        // Open lines from their first edge, then what is left: closed ones.
        let mut starts: Vec<Edge> = next.keys().copied().collect();
        starts.sort_unstable_by_key(|edge| (reached.contains(edge), *edge));
        let mut lips = Vec::new();
        for start in starts {
            let mut points = vec![self.crossing(start, level)];
            let (mut edge, mut is_cliff) = (start, false);
            while let Some((to, steep)) = next.remove(&edge) {
                is_cliff |= steep;
                edge = to;
                points.push(self.crossing(edge, level));
            }
            if is_cliff && points.len() > SHORTEST {
                lips.push(Lip { points: soften(points), height: level });
            }
        }
        lips
    }

    /// Where a contour crosses an edge.
    fn crossing(&self, [x, y, side]: Edge, level: f32) -> Vec2 {
        let step = if side == 0 { UVec2::X } else { UVec2::Y };
        let from = UVec2::new(x, y);
        let (a, b) = (self.smooth(x, y), self.smooth(x + step.x, y + step.y));
        from.as_vec2() + step.as_vec2() * ((level - a) / (b - a)).clamp(0.0, 1.0)
    }
}

/// Rounds the line, then doubles its points. Its two ends stay where they are.
fn soften(mut points: Vec<Vec2>) -> Vec<Vec2> {
    let last = points.len() - 1;
    for _ in 0..3 {
        let before = points.clone();
        for i in 1..last {
            points[i] = (before[i - 1] + before[i] * 2.0 + before[i + 1]) / 4.0;
        }
    }
    let mut out = vec![points[0]];
    for pair in points.windows(2) {
        out.extend([pair[0].lerp(pair[1], 0.25), pair[0].lerp(pair[1], 0.75)]);
    }
    out.push(points[last]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lips(height: impl Fn(f32, f32) -> f32) -> Vec<Lip> {
        let at = |i: usize| height((i % 40) as f32, (i / 40) as f32);
        Heights { width: 40, height: 40, cell: 50.0, at: &at }.lips()
    }

    #[test]
    fn a_steep_slope_makes_one_lip_per_fall() {
        // 0 to 150 m in three cells (45°), going down towards the south.
        let lips = lips(|_, y| ((y - 20.0) * 50.0).clamp(0.0, 150.0) + 1.0);
        assert_eq!(lips.iter().map(|l| l.height).collect::<Vec<_>>(), [120.0, 60.0]);
        for lip in &lips {
            // The low ground, to the south, is on the right: the lip goes east.
            assert!(lip.points[0].x + 35.0 < lip.points.last().unwrap().x);
        }
    }

    #[test]
    fn a_gentle_slope_has_none() {
        assert!(lips(|_, y| y * 25.0).is_empty());
    }

    #[test]
    fn a_steep_hill_is_surrounded() {
        let lips = lips(|x, y| (400.0 - 50.0 * Vec2::new(x - 20.0, y - 20.0).length()).max(0.0));
        let around = lips.iter().find(|l| l.height == 180.0).unwrap();
        assert_eq!(around.points[0], *around.points.last().unwrap());
        assert!(around.points.iter().all(|p| (p.distance(Vec2::splat(20.0)) - 4.4).abs() < 0.5));
    }
}
