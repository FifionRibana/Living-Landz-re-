//! Territory zones: a Voronoi diagram computed from the coordinates alone.
//!
//! There is one seed per square of a grid, moved by a jitter drawn from the square. Any zone
//! can be found again from any of its cells, wherever the map has been generated or not.

use crate::grid::GridCell;
use std::collections::{HashSet, VecDeque};

/// Cells between two seeds before the jitter.
const SPACING: i32 = 16;
/// Largest move of a seed, on each axis.
const JITTER: i32 = 3;
const WORLD_SEED: u64 = 12345;

/// Hex Manhattan distance between two cells.
pub fn hex_distance(a: GridCell, b: GridCell) -> i32 {
    let s1 = -a.q - a.r;
    let s2 = -b.q - b.r;
    ((a.q - b.q).abs() + (a.r - b.r).abs() + (s1 - s2).abs()) / 2
}

/// The seed of a square of the grid. Changing this moves every territory.
fn seed_of_square(x: i32, y: i32) -> GridCell {
    let mut h = WORLD_SEED ^ ((x as u32 as u64) << 32 | y as u32 as u64);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    let jitter = |bits: u64| (bits % (2 * JITTER as u64 + 1)) as i32 - JITTER;
    GridCell {
        q: x * SPACING + jitter(h & 0xffff_ffff),
        r: y * SPACING + jitter(h >> 32),
    }
}

/// The seed of the zone a cell belongs to. On a tie, the smallest (q, r) wins.
pub fn zone_seed(cell: GridCell) -> GridCell {
    let (x, y) = (cell.q.div_euclid(SPACING), cell.r.div_euclid(SPACING));
    // The closest seed is less than two squares away.
    (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dy| seed_of_square(x + dx, y + dy)))
        .min_by_key(|seed| (hex_distance(cell, *seed), seed.q, seed.r))
        .expect("25 squares")
}

/// Every cell of the zone around a seed.
pub fn zone_cells(seed: GridCell) -> Vec<GridCell> {
    let mut cells = Vec::new();
    let mut seen = HashSet::from([seed]);
    let mut queue = VecDeque::from([seed]);
    while let Some(cell) = queue.pop_front() {
        if zone_seed(cell) != seed {
            continue;
        }
        cells.push(cell);
        queue.extend(cell.neighbors().into_iter().filter(|n| seen.insert(*n)));
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(range: std::ops::Range<i32>) -> impl Iterator<Item = GridCell> {
        let rs = range.clone();
        range.flat_map(move |q| rs.clone().map(move |r| GridCell { q, r }))
    }

    #[test]
    fn a_zone_holds_the_cell_it_was_found_from() {
        for cell in cells(-60..60).chain(cells(30_000..30_040)) {
            let seed = zone_seed(cell);
            assert_eq!(zone_seed(seed), seed);
            assert!(hex_distance(cell, seed) <= 20, "{cell:?} is far from {seed:?}");
        }
        for cell in cells(-60..60).step_by(37) {
            assert!(zone_cells(zone_seed(cell)).contains(&cell));
        }
    }

    #[test]
    fn no_closer_seed_is_missed() {
        for cell in cells(-40..40) {
            let closest = cells(-8..9).map(|s| hex_distance(cell, seed_of_square(s.q, s.r)));
            assert_eq!(closest.min(), Some(hex_distance(cell, zone_seed(cell))));
        }
    }

    #[test]
    fn zones_have_the_size_of_a_hamlet() {
        let sizes = cells(-8..8).map(|s| zone_cells(seed_of_square(s.q, s.r)).len());
        let (min, max) = sizes.fold((usize::MAX, 0), |(a, b), n| (a.min(n), b.max(n)));
        assert!(min > 100 && max < 450, "from {min} to {max} cells");
    }
}
