//! The trees of the orchards, in rows, and the hedges along the fields. Port of rangs() and
//! haies() in docs/champs/reference/champs.py. As for the forests, the places are those of
//! grids common to the whole map: two cells of an orchard fit together, and a hedge does not
//! move when a cell further away changes.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use hexx::HexLayout;
use shared::constants::METRES_PER_UNIT;
use shared::farming::{FARMING, Farming, Field, FieldState, Plant};
use shared::grid::{GridCell, GridConfig};
use shared::ground::{chance, to_ground, to_world};
use shared::{StreetData, TerrainChunkId, TreeAge};

use super::atlas::VARIANTS;
use super::layout::Tree;
use crate::rendering::terrain::fields::{GROWING, REACH, grown, look};
use crate::state::resources::{GameDataCache, WorldCache};

/// The bushes of the hedges are young oaks, drawn smaller.
pub const HEDGE: &str = "oak";
/// Between two bushes, in metres.
const HEDGE_STEP: f32 = 3.4;
/// Kept free between a street and a bush, or a tree of an orchard, in metres.
const HEDGE_TO_STREET: f32 = 3.6;
const ORCHARD_TO_STREET: f32 = 4.0;
/// The same between a tree of an orchard and the edge of its field.
const ORCHARD_TO_EDGE: f32 = 2.5;
/// From a cell to the last one that weighs on a point of it.
const AROUND: u32 = 3;
/// More than from the centre of a cell to its corners, in metres.
const CELL: f32 = 34.0;

/// What a cell of a field shows to the trees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    /// Those of the same number are of the same field, as painted on the ground.
    pub field: f32,
    pub orchard: Option<Orchard>,
}

/// An orchard already planted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orchard {
    pub species: i16,
    age: TreeAge,
    /// Between two trees, in metres.
    spacing: f32,
    /// Of the rows, in degrees on the ground.
    angle: i16,
}

impl Plot {
    pub fn new(field: &Field, farming: &Farming) -> Self {
        let orchard = match field.crop.and_then(|id| farming.plant(id)) {
            Some(Plant::Orchard(orchard)) if field.state == FieldState::Sown => Some(Orchard {
                species: orchard.params.tree_type_id,
                age: match field.age_days / FARMING.orchard_full_days {
                    grown if grown >= 1.0 => TreeAge::Adult,
                    grown if grown > 0.4 => TreeAge::Young,
                    _ => TreeAge::Sapling,
                },
                spacing: orchard.params.spacing_m,
                angle: field.row_angle,
            }),
            _ => None,
        };
        Self { field: look(field, |id| farming.plant(id)).key, orchard }
    }
}

/// The cells of the fields, as the trees were last told.
#[derive(Resource, Default)]
pub struct Plots(pub HashMap<GridCell, Plot>);

/// Has the trees planted again where a field changed, or where its trees grew up.
pub fn follow_fields(
    time: Res<Time>,
    game: Res<GameDataCache>,
    grid: Res<GridConfig>,
    world: Option<ResMut<WorldCache>>,
    mut plots: ResMut<Plots>,
    mut next: Local<f32>,
    mut seen: Local<u64>,
) {
    let Some(mut world) = world else { return };
    let world = world.bypass_change_detection();
    if *seen == world.fields_version() && time.elapsed_secs() < *next {
        return;
    }
    (*seen, *next) = (world.fields_version(), time.elapsed_secs() + GROWING);
    let now: HashMap<_, _> =
        grown(world, &game).map(|field| (field.cell, Plot::new(&field, &game.farming))).collect();
    for chunk in changed(&grid.layout, &plots.0, &now) {
        world.change_ground(chunk);
    }
    plots.0 = now;
}

/// The chunks where a tree may differ.
fn changed(
    layout: &HexLayout,
    before: &HashMap<GridCell, Plot>,
    now: &HashMap<GridCell, Plot>,
) -> HashSet<TerrainChunkId> {
    let cells = before.keys().chain(now.keys().filter(|cell| !before.contains_key(cell)));
    cells
        .filter(|cell| before.get(cell) != now.get(cell))
        .flat_map(|cell| cell.to_hex().range(AROUND))
        .map(|cell| GridCell::from_hex(&cell).to_chunk_id(layout))
        .collect()
}

/// The cells of a chunk with a field, or beside one: a hedge may stand there.
pub fn cells(layout: &HexLayout, plots: &HashMap<GridCell, Plot>, chunk: TerrainChunkId) -> Vec<GridCell> {
    let all: HashSet<GridCell> =
        plots.keys().flat_map(|cell| cell.to_hex().range(1)).map(|cell| GridCell::from_hex(&cell)).collect();
    all.into_iter().filter(|cell| cell.to_chunk_id(layout) == chunk).collect()
}

/// The part of the weight of each field at a point: the heaviest is the one painted there.
/// Nobody's ground counts as one.
struct Weights(Vec<(Option<f32>, f32)>);

impl Weights {
    /// In metres from the edge, for each unit between the weights of two fields.
    const EDGE: f32 = 30.0;

    /// `around`: the centres of the cells close enough, and their fields.
    fn at(p: Vec2, around: &[(Vec2, Option<f32>)]) -> Self {
        let mut all: Vec<(Option<f32>, f32)> = Vec::new();
        for (center, field) in around {
            let near = 1.0 - center.distance_squared(p) / (REACH * REACH) as f32;
            if near > 0.0 {
                match all.iter_mut().find(|(known, _)| known == field) {
                    Some((_, weight)) => *weight += near.powi(3),
                    None => all.push((*field, near.powi(3))),
                }
            }
        }
        let total: f32 = all.iter().map(|(_, weight)| weight).sum();
        all.iter_mut().for_each(|(_, weight)| *weight /= total);
        Self(all)
    }

    /// Metres from the edge of a field, less than 0 outside.
    fn inside(&self, field: f32) -> f32 {
        let (own, others): (Vec<_>, Vec<_>) = self.0.iter().partition(|(known, _)| *known == Some(field));
        let heaviest = |all: Vec<(_, f32)>| all.iter().map(|(_, weight)| *weight).fold(0.0, f32::max);
        (heaviest(own) - heaviest(others)) * Self::EDGE
    }

    /// Whether a hedge stands there: between two fields, or between a field and the grass.
    fn is_border(&self) -> bool {
        let mut sorted: Vec<f32> = self.0.iter().map(|(_, weight)| *weight).collect();
        sorted.sort_by(|a, b| b.total_cmp(a));
        let second = sorted.get(1).copied().unwrap_or(0.0);
        sorted.first().is_some_and(|first| (first - second) * Self::EDGE < 1.5)
            && self.0.iter().any(|(field, weight)| field.is_some() && *weight > 0.12)
    }
}

fn around(layout: &HexLayout, cell: GridCell, plots: &HashMap<GridCell, Plot>) -> Vec<(Vec2, Option<f32>)> {
    let field = |cell| plots.get(&GridCell::from_hex(&cell)).map(|plot| plot.field);
    let cells = cell.to_hex().range(AROUND);
    cells.map(|cell| (to_ground(layout.hex_to_world_pos(cell)), field(cell))).collect()
}

/// Metres on the ground from a point to the edge of the nearest street. Streets are as wide in
/// every direction on the screen, not on the ground.
pub fn to_street(streets: &[StreetData], p: Vec2) -> f32 {
    let mut nearest = f32::MAX;
    for street in streets {
        for ends in street.points.windows(2) {
            let [a, b] = [ends[0], ends[1]].map(Vec2::from);
            let across = (b - a).perp().normalize_or_zero();
            let half = street.width / 2.0 * METRES_PER_UNIT / (across * Vec2::new(1.414_213_6, 0.707_106_8)).length();
            let (a, b) = (to_ground(a), to_ground(b));
            let t = ((p - a).dot(b - a) / a.distance_squared(b).max(1e-6)).clamp(0.0, 1.0);
            nearest = nearest.min(p.distance(a.lerp(b, t)) - half);
        }
    }
    nearest
}

/// The trees of an orchard on one of its cells: a straight grid, turned as the rows.
/// `to_street` gives the metres from a point of the ground.
pub fn rows(
    layout: &HexLayout,
    cell: GridCell,
    plots: &HashMap<GridCell, Plot>,
    to_street: impl Fn(Vec2) -> f32,
) -> Vec<Tree> {
    let Some(Plot { field, orchard: Some(orchard) }) = plots.get(&cell) else { return vec![] };
    let along = Vec2::from_angle(f32::from(orchard.angle).to_radians());
    let center = to_ground(layout.hex_to_world_pos(cell.to_hex()));
    let [s, t] = [along.perp(), along].map(|way| (way.dot(center) / orchard.spacing).round() as i64);
    let reach = (CELL / orchard.spacing) as i64 + 2;
    let around = around(layout, cell, plots);
    let mut trees = Vec::new();
    for i in s - reach..=s + reach {
        for j in t - reach..=t + reach {
            let staggered = j as f32 + i.rem_euclid(2) as f32 * 0.5;
            let p = (along.perp() * i as f32 + along * staggered) * orchard.spacing;
            if layout.world_pos_to_hex(to_world(p)) != cell.to_hex()
                || Weights::at(p, &around).inside(*field) < ORCHARD_TO_EDGE
                || to_street(p) < ORCHARD_TO_STREET
            {
                continue;
            }
            let draw = |k| chance(&[i, j, k]);
            let shade = draw(4);
            trees.push(Tree {
                foot: to_world(p + (Vec2::new(draw(1), draw(2)) - 0.5) * 0.5),
                species: 0,
                age: orchard.age,
                variant: (draw(3) * VARIANTS as f32) as usize,
                mirrored: shade < 0.5,
                size: 0.95 + 0.12 * shade,
                shade,
            });
        }
    }
    trees
}

/// The bushes on a cell: sown on a grid, and kept only at the edge of the fields.
pub fn hedges(
    layout: &HexLayout,
    cell: GridCell,
    plots: &HashMap<GridCell, Plot>,
    to_street: impl Fn(Vec2) -> f32,
) -> Vec<Tree> {
    let around = around(layout, cell, plots);
    if around.iter().all(|(_, field)| *field == around[0].1) {
        return vec![];
    }
    let center = (to_ground(layout.hex_to_world_pos(cell.to_hex())) / HEDGE_STEP).round();
    let (ci, cj) = (center.x as i64, center.y as i64);
    let reach = (CELL / HEDGE_STEP) as i64 + 1;
    let mut bushes = Vec::new();
    for i in ci - reach..=ci + reach {
        for j in cj - reach..=cj + reach {
            // A hedge has gaps, 30 m long.
            if chance(&[i.div_euclid(9), j.div_euclid(9), 13]) > 0.78 {
                continue;
            }
            let draw = |k| chance(&[i, j, k]);
            let p = (Vec2::new(i as f32, j as f32) + (Vec2::new(draw(11), draw(12)) - 0.5) * 0.7) * HEDGE_STEP;
            let foot = to_world(p);
            if layout.world_pos_to_hex(foot) != cell.to_hex()
                || !Weights::at(p, &around).is_border()
                || to_street(p) < HEDGE_TO_STREET
            {
                continue;
            }
            let shade = draw(15);
            bushes.push(Tree {
                foot,
                species: 0,
                age: TreeAge::Young,
                variant: (draw(14) * VARIANTS as f32) as usize,
                mirrored: shade < 0.5,
                size: 0.36 + 0.2 * shade,
                shade: shade * 0.6,
            });
        }
    }
    bushes
}

#[cfg(test)]
mod tests {
    use shared::constants::{HEX_RATIO, HEX_SIZE};

    use super::*;

    fn layout() -> HexLayout {
        HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE)
    }

    /// An orchard of apple trees, and wheat on its right.
    fn country() -> HashMap<GridCell, Plot> {
        let orchard = Orchard { species: 101, age: TreeAge::Adult, spacing: 6.5, angle: 33 };
        let cells = (0..7).flat_map(|q: i32| (0..3).map(move |row| GridCell { q, r: row - q.div_euclid(2) }));
        cells
            .map(|cell| {
                let is_orchard = cell.q < 4;
                (cell, Plot { field: if is_orchard { 1.0 } else { 2.0 }, orchard: is_orchard.then_some(orchard) })
            })
            .collect()
    }

    /// How many, then the sums of the variants, of the places on the ground and of the shades.
    fn check(trees: &[Tree], (count, variants, x, y, shades): (usize, usize, f32, f32, f32)) {
        let feet: Vec2 = trees.iter().map(|tree| to_ground(tree.foot)).sum();
        assert_eq!((trees.len(), trees.iter().map(|tree| tree.variant).sum::<usize>()), (count, variants));
        assert!(feet.distance(Vec2::new(x, y)) < 0.5, "{feet}");
        assert!((trees.iter().map(|tree| tree.shade).sum::<f32>() - shades).abs() < 0.01);
    }

    #[test]
    fn rows_and_hedges_are_those_of_the_reference() {
        // rangs() and haies() of docs/champs/reference/champs.py, with the cells of the game,
        // without a street then with one.
        let (layout, plots) = (layout(), country());
        let around = cells_of(&plots);
        let street = |p: Vec2| (p.y + 60.0).abs() - 4.0;
        let all = |make: &dyn Fn(GridCell) -> Vec<Tree>| around.iter().flat_map(|cell| make(*cell)).collect::<Vec<_>>();
        let away = |_| f32::MAX;
        check(&all(&|cell| rows(&layout, cell, &plots, away)), (402, 619, -7859.8, -32843.35, 199.451));
        check(&all(&|cell| rows(&layout, cell, &plots, street)), (353, 531, -7317.63, -29887.62, 173.818));
        check(&all(&|cell| hedges(&layout, cell, &plots, away)), (132, 206, 1161.37, -13305.45, 64.587 * 0.6));
        check(&all(&|cell| hedges(&layout, cell, &plots, street)), (122, 189, 1071.84, -12711.05, 59.147 * 0.6));
    }

    fn cells_of(plots: &HashMap<GridCell, Plot>) -> Vec<GridCell> {
        let chunks: HashSet<_> =
            plots.keys().flat_map(|c| c.to_hex().range(1)).map(|c| GridCell::from_hex(&c).to_chunk_id(&layout())).collect();
        chunks.into_iter().flat_map(|chunk| cells(&layout(), plots, chunk)).collect()
    }

    #[test]
    fn a_change_only_touches_the_chunks_around() {
        let (layout, before) = (layout(), country());
        assert!(changed(&layout, &before, &before).is_empty());
        let mut now = before.clone();
        let cell = GridCell { q: 6, r: -3 };
        now.remove(&cell).unwrap();
        let chunks = changed(&layout, &before, &now);
        assert!(chunks.contains(&cell.to_chunk_id(&layout)) && chunks.len() <= 4);
        // Whatever moved is in one of them.
        let of = |plots: &HashMap<GridCell, Plot>, cell| {
            [hedges(&layout, cell, plots, |_| 99.0), rows(&layout, cell, plots, |_| 99.0)]
        };
        for cell in cells_of(&before).into_iter().filter(|cell| !chunks.contains(&cell.to_chunk_id(&layout))) {
            assert_eq!(of(&before, cell), of(&now, cell));
        }
    }

    #[test]
    fn a_street_is_as_wide_on_the_screen_whatever_its_way() {
        let cells = [GridCell { q: 0, r: 0 }, GridCell { q: 1, r: 0 }];
        for (end, beside) in [(Vec2::new(90.0, 0.0), Vec2::new(45.0, 6.0)), (Vec2::new(0.0, 90.0), Vec2::new(6.0, 45.0))] {
            let street = StreetData { cells, points: vec![[0.0, 0.0], end.into()], width: 12.0, paved: false };
            assert!(to_street(&[street], to_ground(beside)).abs() < 1e-3);
        }
    }
}
