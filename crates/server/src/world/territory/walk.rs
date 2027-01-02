//! Where a team that marks out a parcel goes. As the parcels, it stays on the server.

use std::collections::{HashMap, HashSet};

use shared::grid::{GridCell, hex_distance};

use super::parcels::Parcels;

impl Parcels {
    /// The sides where a team may be sent: for each parcel that touches this land, the cell of ours
    /// at the middle of their common limit. Players only get the cells.
    pub fn sides(&self, ours: &HashSet<GridCell>) -> HashMap<GridCell, GridCell> {
        let mut limits: HashMap<GridCell, HashSet<GridCell>> = HashMap::new();
        for cell in ours {
            for next in cell.neighbors().into_iter().filter(|next| !ours.contains(next)) {
                limits.entry(self.parcel_of(next)).or_default().insert(*cell);
            }
        }
        let middle = |limit: HashSet<GridCell>| {
            let flat = |cell: &GridCell| (f64::from(cell.q), f64::from(2 * cell.r + cell.q));
            let count = limit.len() as f64;
            let (x, y) = limit.iter().map(flat).fold((0.0, 0.0), |sum, at| (sum.0 + at.0, sum.1 + at.1));
            let (x, y) = (x / count, y / count);
            let far = |cell: &GridCell| {
                let at = flat(cell);
                (at.0 - x).powi(2) * 3.0 + (at.1 - y).powi(2)
            };
            let closer = |a: &GridCell, b: &GridCell| far(a).total_cmp(&far(b)).then((a.q, a.r).cmp(&(b.q, b.r)));
            limit.into_iter().min_by(closer).expect("a limit has cells")
        };
        limits.into_iter().map(|(seed, limit)| (seed, middle(limit))).collect()
    }
}

/// The cells on the edge of a land, in the order of a walk along it.
fn edge(land: &[GridCell]) -> Vec<GridCell> {
    let all: HashSet<&GridCell> = land.iter().collect();
    let inside = |cell: &GridCell| cell.neighbors().iter().all(|next| all.contains(next));
    let mut left: Vec<GridCell> = land.iter().filter(|cell| !inside(cell)).copied().collect();
    let mut walk: Vec<GridCell> = Vec::new();
    while !left.is_empty() {
        let next = |cell: &GridCell| (walk.last().map_or(0, |at| hex_distance(*at, *cell)), cell.q, cell.r);
        let i = (0..left.len()).min_by_key(|&i| next(&left[i])).expect("not empty");
        walk.push(left.swap_remove(i));
    }
    walk
}

/// Where the posts of a parcel go, one after the other: along what is not yet a limit of ours, nor
/// of another. Only their number is kept, so the order never changes on the way.
pub fn posts(parcel: &[GridCell], ours: &HashSet<GridCell>, taken: impl Fn(&GridCell) -> bool) -> Vec<GridCell> {
    let marked = |cell: &GridCell| taken(cell) || cell.neighbors().iter().any(|next| ours.contains(next));
    edge(parcel).into_iter().filter(|cell| !marked(cell)).collect()
}

#[cfg(test)]
mod tests {
    use shared::territory::{Soil, TERRITORY, hours};

    use super::*;

    /// See `tests/data/surveys.py`.
    #[derive(serde::Deserialize)]
    struct Reference {
        world_seed: u64,
        level: f64,
        helpers: usize,
        surveys: Vec<Survey>,
    }

    #[derive(serde::Deserialize)]
    struct Survey {
        home: [i32; 2],
        parcel: [i32; 2],
        side: [i32; 2],
        /// Another domain has some of the cells.
        shared: bool,
        posts: Vec<[i32; 2]>,
        /// When each is set, in hours of work.
        at: Vec<f64>,
    }

    fn soil(cell: &GridCell) -> Soil {
        use Soil::*;
        [Plain, Forest, Rock, River, Sea, Field][(cell.q * 7 + cell.r * 3).rem_euclid(6) as usize]
    }

    #[test]
    fn a_team_walks_as_in_the_reference() {
        let reference: Reference = serde_json::from_str(include_str!("../../../tests/data/surveys.json")).unwrap();
        let parcels = Parcels::new(reference.world_seed);
        let cell = |[q, r]: [i32; 2]| GridCell { q, r };
        assert!(reference.surveys.len() > 60);
        for survey in reference.surveys {
            let ours: HashSet<GridCell> = parcels.cells_of(cell(survey.home)).into_iter().collect();
            let parcel = cell(survey.parcel);
            assert_eq!(parcels.sides(&ours)[&parcel], cell(survey.side));
            let taken = |cell: &GridCell| survey.shared && (cell.q * 5 + cell.r).rem_euclid(11) == 0;
            let posts = posts(&parcels.cells_of(parcel), &ours, taken);
            assert_eq!(posts, survey.posts.iter().copied().map(cell).collect::<Vec<_>>());
            let mut at = TERRITORY.expansion.start_hours;
            for (post, expected) in posts.iter().zip(survey.at) {
                at += hours(soil(post), reference.level, reference.helpers);
                assert!((at - expected).abs() < 1e-5, "{at} {expected}");
            }
        }
    }

    #[test]
    fn a_hole_in_our_land_needs_no_post() {
        let hole = GridCell { q: 0, r: 0 };
        let ours = hole.neighbors().into_iter().collect();
        assert_eq!(posts(&[hole], &ours, |_| false), []);
    }
}
