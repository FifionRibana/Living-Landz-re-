//! Where the houses of a cell go. Everything comes from the cell and its six neighbours,
//! never from the order of loading; a house never moves when its cell changes level.
//! Port of docs/maisons/reference/rangement.py, without the streets for now.
//!
//! Lengths are in metres on the ground, from the centre of the cell.

use bevy::prelude::*;
use hexx::{Hex, HexLayout};
use shared::constants::METRES_PER_UNIT;

use super::chance;
use super::fold::{Front, House, Ridge, Roof, Wall};

/// By level, from 1 to 12: people in a cell, as in `BuildingTypeEnum::housing_capacity`.
const PEOPLE: [f32; 13] = [0., 10., 17., 28., 45., 70., 105., 150., 210., 285., 370., 460., 555.];
/// Square metres of floor for each of them.
const ROOM: [f32; 13] = [0., 12., 11., 10., 8.5, 8., 7.5, 6.5, 6., 5.6, 5.2, 4.9, 4.6];
const FLOORS: [u32; 13] = [0, 1, 1, 1, 2, 2, 2, 2, 3, 3, 4, 4, 5];
const MOST_FLOORS: u32 = 5;
/// Plots tried in each cell.
const TRIES: i64 = 40;

/// From an offset in world units to metres on the ground, and back.
pub fn to_ground(world: Vec2) -> Vec2 {
    let (across, down) = (world.x, -2.0 * world.y);
    Vec2::new(down + across, down - across) / 2.0 * METRES_PER_UNIT
}

pub fn to_world(ground: Vec2) -> Vec2 {
    Vec2::new(ground.x - ground.y, -(ground.x + ground.y) / 2.0) / METRES_PER_UNIT
}

/// A rectangle on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub center: Vec2,
    pub axis: Vec2,
    pub half: Vec2,
}

impl Rect {
    pub fn corners(&self, margin: f32) -> [Vec2; 4] {
        let (u, v) = (self.axis * (self.half.x + margin), self.axis.perp() * (self.half.y + margin));
        [self.center - u - v, self.center + u - v, self.center + u + v, self.center - u + v]
    }

    pub fn contains(&self, p: Vec2, margin: f32) -> bool {
        let p = p - self.center;
        p.dot(self.axis).abs() < self.half.x + margin
            && p.dot(self.axis.perp()).abs() < self.half.y + margin
    }

    /// Whether two rectangles overlap by more than `slack` on each side.
    pub fn touches(&self, other: &Rect, slack: f32) -> bool {
        let reach = self.half.length() + other.half.length();
        if self.center.distance_squared(other.center) > reach * reach {
            return false;
        }
        let (a, b) = (self.corners(-slack), other.corners(-slack));
        let span = |points: &[Vec2; 4], axis: Vec2| {
            points.iter().map(|p| p.dot(axis)).fold((f32::MAX, f32::MIN), |(low, high), d| {
                (low.min(d), high.max(d))
            })
        };
        [self.axis, self.axis.perp(), other.axis, other.axis.perp()].iter().all(|axis| {
            let (a, b) = (span(&a, *axis), span(&b, *axis));
            a.1 > b.0 && b.1 > a.0
        })
    }
}

/// A place for one house. The smaller key wins over the larger one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plot {
    rect: Rect,
    key: [i64; 4],
}

/// Plots strewn over a cell; `offset` is its centre.
fn plots(layout: &HexLayout, cell: Hex, offset: Vec2) -> impl Iterator<Item = Plot> {
    (0..TRIES).filter_map(move |i| {
        let draw = |k| chance(&[cell.x as i64, cell.y as i64, i, k]);
        let p = Vec2::new(draw(20) - 0.5, draw(21) - 0.5) * 62.0;
        (layout.world_pos_to_hex(to_world(p)) == Hex::ZERO).then(|| Plot {
            rect: Rect {
                center: offset + p,
                axis: Vec2::from_angle(draw(22) * std::f32::consts::PI),
                half: Vec2::new(6.0 + 3.5 * draw(23), 5.5 + 2.5 * draw(24)) / 2.0,
            },
            key: [2, cell.x as i64, cell.y as i64, i],
        })
    })
}

/// The plots of a cell that hinder nothing. A plot gives way to ANY plot that comes before
/// it, even one that was itself refused: otherwise the answer would depend on cells further
/// and further away.
fn free_plots(layout: &HexLayout, cell: Hex) -> Vec<Plot> {
    // The offsets are small whatever the place on the map, so the numbers stay exact.
    let layout = &HexLayout { origin: Vec2::ZERO, ..layout.clone() };
    let own: Vec<Plot> = plots(layout, cell, Vec2::ZERO).collect();
    let mut all = own.clone();
    for step in Hex::NEIGHBORS_COORDS {
        all.extend(plots(layout, cell + step, to_ground(layout.hex_to_world_pos(step))));
    }
    own.into_iter()
        .filter(|p| !all.iter().any(|q| q.key < p.key && p.rect.touches(&q.rect, 0.15)))
        .collect()
}

#[derive(Clone, Copy)]
struct Placed {
    plot: Plot,
    rect: Rect,
    floors: u32,
    /// Of the house itself: the old ones change little by little.
    level: usize,
}

/// The houses of a cell, from the first built to the last. `buildable` refuses the plots in
/// the water or on a slope.
fn place(plots: Vec<Plot>, level: usize, seed: i64, buildable: impl Fn(&Rect) -> bool) -> Vec<Placed> {
    let mut plots: Vec<(f32, Plot)> = plots
        .into_iter()
        .filter(|p| buildable(&p.rect))
        .map(|p| (chance(&[seed, p.key[0], p.key[1], p.key[2], p.key[3], 7]), p))
        .collect();
    plots.sort_by(|(a, p), (b, q)| (p.key[0], *a).partial_cmp(&(q.key[0], *b)).unwrap());

    let mut houses: Vec<Placed> = Vec::new();
    let mut housed = 0.0;
    // Level after level, so that no house is ever taken away.
    for level in 1..=level {
        let before = houses.len();
        houses.clear();
        housed = 0.0;
        for (i, (_, plot)) in plots.iter().enumerate() {
            if housed >= PEOPLE[level] * 0.96 && i >= before {
                break;
            }
            let draw = |k| chance(&[seed, plot.key[0], plot.key[1], plot.key[2], plot.key[3], k]);
            let own = level.saturating_sub((draw(3) * 3.0) as usize).max(1);
            let floors = (FLOORS[own] - (draw(4) < 0.3) as u32).max(1);
            let size = match own {
                ..4 => 0.80,
                4..7 => 0.92,
                _ => 1.0,
            };
            let rect = Rect { half: plot.rect.half * size, ..plot.rect };
            housed += area(&rect) * floors as f32 / ROOM[level];
            houses.push(Placed { plot: *plot, rect, floors, level: own });
        }
    }
    // The cell is full and beds are missing: add floors.
    for i in 0..houses.len() * 2 {
        if housed >= PEOPLE[level] * 0.96 {
            break;
        }
        let i = i % houses.len();
        let house = &mut houses[i];
        if house.floors < MOST_FLOORS && house.level >= 5 {
            house.floors += 1;
            housed += area(&house.rect) / ROOM[level];
        }
    }
    houses
}

fn area(rect: &Rect) -> f32 {
    4.0 * rect.half.x * rect.half.y
}

/// What a cell is built of, until the server knows: the only place to change then.
fn materials(level: usize) -> (Wall, Roof) {
    match level {
        ..=3 => (Wall::Wood, Roof::Thatch),
        4..=6 => (Wall::HalfTimber, Roof::Tile),
        7..=9 => (Wall::Sandstone, Roof::Tile),
        _ => (Wall::Limestone, Roof::Slate),
    }
}

/// The houses of a cell of level 1 to 12. `seed` is the building's, `buildable` gets
/// rectangles from the centre of the cell.
pub fn houses(
    layout: &HexLayout,
    cell: Hex,
    level: usize,
    seed: i64,
    buildable: impl Fn(&Rect) -> bool,
) -> Vec<House> {
    let (wall, roof) = materials(level);
    place(free_plots(layout, cell), level, seed, buildable)
        .into_iter()
        .map(|Placed { plot, rect, floors, level }| {
            let [a, b, c, d] = plot.key;
            let draw = |k| chance(&[a, b, c, d, k]);
            let (width, depth) = (2.0 * rect.half.x, 2.0 * rect.half.y);
            House {
                center: rect.center,
                angle: rect.axis.to_angle(),
                width,
                depth,
                floors,
                wall,
                roof,
                front: Front::Home,
                ridge: if width > 11.5 && level >= 7 {
                    Ridge::Hipped
                } else if width > depth * 1.15 || draw(12) < 0.6 {
                    Ridge::Along
                } else {
                    Ridge::Gable
                },
                street_side: 1.0,
                dormers: if level >= 10 && draw(14) < 0.6 { 2 } else { 0 },
                sign: None,
                snow: false,
                seed: (draw(13) * 1e6) as i64,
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

    fn all(cell: Hex, level: usize) -> Vec<Placed> {
        place(free_plots(&layout(), cell), level, 7, |_| true)
    }

    #[test]
    fn ground_and_world_are_inverse() {
        let p = Vec2::new(12.0, -7.0);
        assert!(to_ground(to_world(p)).distance(p) < 1e-4);
    }

    #[test]
    fn no_house_goes_when_the_level_rises() {
        for cell in Hex::ZERO.range(3) {
            for level in 1..12 {
                let (before, after) = (all(cell, level), all(cell, level + 1));
                assert!(before.len() <= after.len());
                for (a, b) in before.iter().zip(&after) {
                    assert_eq!(a.plot, b.plot);
                    assert!(a.level <= b.level);
                }
            }
        }
    }

    #[test]
    fn no_house_overlaps_another_even_between_cells() {
        // Near the origin, then at the end of a map of 400 km.
        for middle in [Hex::ZERO, Hex::new(7000, 3500)] {
            let houses: Vec<Rect> = middle
                .range(3)
                .flat_map(|cell| {
                    let offset = to_ground(layout().hex_to_world_pos(cell - middle));
                    all(cell, 12).into_iter().map(move |h| Rect { center: h.rect.center + offset, ..h.rect })
                })
                .collect();
            assert!(houses.len() > 200);
            for (i, a) in houses.iter().enumerate() {
                assert!(!houses[..i].iter().any(|b| a.touches(b, 0.16)));
            }
        }
    }

    #[test]
    fn cells_house_most_of_their_people() {
        for level in 1..=12 {
            let cells: Vec<Hex> = Hex::ZERO.range(4).collect();
            let share = cells.iter().map(|cell| {
                let housed: f32 = all(*cell, level).iter().map(|h| area(&h.rect) * h.floors as f32 / ROOM[level]).sum();
                (housed / PEOPLE[level]).min(1.0)
            }).sum::<f32>() / cells.len() as f32;
            assert!(share > 0.6, "level {level}: {share}");
        }
    }

    #[test]
    fn refused_ground_stays_empty() {
        let houses = houses(&layout(), Hex::ZERO, 12, 7, |r| r.center.x > 0.0);
        assert!(!houses.is_empty() && houses.iter().all(|h| h.center.x > 0.0));
    }
}
