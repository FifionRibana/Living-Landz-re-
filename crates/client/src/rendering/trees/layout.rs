//! Where the trees of a cell stand. The places are those of a lattice common to the whole
//! map, so the cells don't show, and each place decides alone of its tree: a lower density
//! takes trees away, the others never move nor change.
//! Port of arbres_de_case() in docs/arbres/reference/planter.py.

use bevy::prelude::*;
use hexx::HexLayout;
use shared::grid::GridCell;
use shared::ground::{chance, to_ground, to_world};
use shared::{Forest, TreeAge};

use super::atlas::VARIANTS;

const SEED: i64 = 7;
/// Between two places, in metres.
const STEP: f32 = 12.0;
/// A cell reaches 30 m from its centre, and a place moves by 5 m.
const REACH: i64 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    /// Foot of the trunk, in world units.
    pub foot: Vec2,
    /// 0 for the main species of the cell, 1 and 2 for its companions.
    pub species: usize,
    pub age: TreeAge,
    pub variant: usize,
    pub mirrored: bool,
    pub size: f32,
    /// From 0 to 1.
    pub shade: f32,
}

pub fn trees(layout: &HexLayout, cell: GridCell, forest: &Forest) -> Vec<Tree> {
    let center = (to_ground(layout.hex_to_world_pos(cell.to_hex())) / STEP).round();
    let (ci, cj) = (center.x as i64, center.y as i64);
    let mut places = Vec::new();
    for i in ci - REACH..=ci + REACH {
        for j in cj - REACH..=cj + REACH {
            let moved = |n, k| (n as f32 + (chance(&[SEED, i, j, k]) - 0.5) * 0.8) * STEP;
            let foot = to_world(Vec2::new(moved(i, 1), moved(j, 2)));
            if layout.world_pos_to_hex(foot) == cell.to_hex() {
                places.push((chance(&[SEED, i, j, 3]), foot, i, j));
            }
        }
    }
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    places.truncate((places.len() as f32 * forest.density).round() as usize);

    let known = forest.species.iter().filter(|id| **id != 0).count();
    places
        .into_iter()
        .map(|(_, foot, i, j)| {
            let draw = |k| chance(&[SEED, i, j, k]);
            let species = match draw(4) {
                r if r < 0.65 => 0,
                r if r < 0.88 => 1,
                _ => 2,
            };
            Tree {
                foot,
                species: species.min(known.saturating_sub(1)),
                age: TreeAge::get_tree_age((forest.age as f32 * (0.55 + 0.9 * draw(5))) as u32),
                variant: (draw(6) * VARIANTS as f32) as usize,
                mirrored: draw(7) < 0.5,
                size: 0.9 + 0.2 * draw(8),
                shade: draw(9),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::constants::{HEX_RATIO, HEX_SIZE};

    fn layout() -> HexLayout {
        HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE)
    }

    fn forest(density: f32) -> Forest {
        Forest { species: [3, 10, 12], density, age: 60 }
    }

    #[test]
    fn trees_match_the_reference() {
        // planter.py with KM = 108/40.5: centre of the cell, number of trees, the first one
        // from the left.
        const CASES: [(Vec2, usize, Tree); 3] = [
            (Vec2::new(0.0, 0.0), 8, Tree { foot: Vec2::new(-25.77, 14.33), species: 0, age: TreeAge::Mature, variant: 3, mirrored: true, size: 0.916, shade: 0.381 }),
            (Vec2::new(-648.0, -216.0), 7, Tree { foot: Vec2::new(-662.79, -209.16), species: 0, age: TreeAge::Mature, variant: 0, mirrored: false, size: 0.989, shade: 0.811 }),
            (Vec2::new(2160.0, 1620.0), 7, Tree { foot: Vec2::new(2129.51, 1627.62), species: 0, age: TreeAge::Mature, variant: 3, mirrored: true, size: 0.939, shade: 0.096 }),
        ];
        for (center, count, expected) in CASES {
            let cell = GridCell::from_hex(&layout().world_pos_to_hex(center));
            let trees = trees(&layout(), cell, &forest(0.6));
            assert_eq!(trees.len(), count);
            let first = trees.iter().min_by(|a, b| a.foot.x.total_cmp(&b.foot.x)).unwrap();
            assert!(first.foot.distance(expected.foot) < 0.02, "{first:?}");
            assert!((first.size - expected.size).abs() < 1e-3 && (first.shade - expected.shade).abs() < 1e-3);
            assert_eq!(Tree { foot: expected.foot, size: expected.size, shade: expected.shade, ..*first }, expected);
        }
    }

    #[test]
    fn a_lower_density_moves_no_tree() {
        for (q, r) in (-6..6).flat_map(|q| (-6..6).map(move |r| (q, r))) {
            let at = |density| trees(&layout(), GridCell { q, r }, &forest(density));
            let mut denser = at(1.0);
            assert!((8..=16).contains(&denser.len()), "{}", denser.len());
            for tenth in (0..10).rev() {
                let trees = at(tenth as f32 / 10.0);
                assert!(trees.iter().all(|tree| denser.contains(tree)));
                denser = trees;
            }
            assert!(denser.is_empty());
        }
    }
}
