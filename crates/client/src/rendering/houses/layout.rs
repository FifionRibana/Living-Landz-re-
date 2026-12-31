//! Where the houses of a cell go. Everything comes from the cell and its six neighbours,
//! never from the order of loading; a house never moves when its cell changes level.
//! Port of docs/maisons/reference/rangement.py.
//!
//! Lengths are in metres on the ground, from the centre of the cell.

use bevy::prelude::*;
use hexx::{Hex, HexLayout};
use shared::StreetData;
use shared::constants::METRES_PER_UNIT;
use shared::ground::{chance, to_ground, to_world};
use shared::kit::{Front, Ridge, Roof, Wall};
use shared::land::Rect;

use super::fold::House;

/// By level, from 1 to 12: people in a cell, as in `BuildingTypeEnum::housing_capacity`.
const PEOPLE: [f32; 13] = [0., 10., 17., 28., 45., 70., 105., 150., 210., 285., 370., 460., 555.];
/// Square metres of floor for each of them.
const ROOM: [f32; 13] = [0., 12., 11., 10., 8.5, 8., 7.5, 6.5, 6., 5.6, 5.2, 4.9, 4.6];
const FLOORS: [u32; 13] = [0, 1, 1, 1, 2, 2, 2, 2, 3, 3, 4, 4, 5];
const MOST_FLOORS: u32 = 5;
/// Plots tried in each cell.
const TRIES: i64 = 40;

/// A place for one house.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plot {
    rect: Rect,
    /// The cell its centre is in.
    cell: Hex,
    /// The rank comes first: 0 and 1 along a street, 2 elsewhere. The smaller key wins over
    /// the larger one.
    key: [i64; 7],
    /// The side of the house the street is on: 1 or -1.
    street_side: f32,
}

impl Plot {
    fn rank(&self) -> i64 {
        self.key[0]
    }

    /// A number of its own, from 0 to 1.
    fn chance(&self, seed: i64, k: i64) -> f32 {
        let [a, b, c, d, e, f, g] = self.key;
        chance(&[seed, a, b, c, d, e, f, g, k])
    }
}

/// A piece of street between two cells, cut in plots. All is measured from the centre of the
/// first cell, whichever cell asks: all agree on the plots.
pub struct Street {
    cells: [Hex; 2],
    /// The cells its line goes through.
    enters: Vec<Hex>,
    /// Straight pieces of it.
    strips: Vec<Rect>,
    plots: Vec<Plot>,
}

impl Street {
    pub fn new(layout: &HexLayout, street: &StreetData) -> Self {
        let cells = street.cells.map(|cell| cell.to_hex());
        let origin = layout.hex_to_world_pos(cells[0]);
        let layout = &HexLayout { origin: Vec2::ZERO, ..layout.clone() };
        let cell_at = |p: Vec2| cells[0] + layout.world_pos_to_hex(to_world(p));
        let line = Line(street.points.iter().map(|p| to_ground(Vec2::from(*p) - origin)).collect());
        let width = street.width * METRES_PER_UNIT;

        let mut enters: Vec<Hex> = line.0.iter().map(|p| cell_at(*p)).collect();
        enters.dedup();
        let pieces = line.0.windows(2).filter(|p| p[0].distance(p[1]) > 0.1);
        let strips = pieces
            .map(|p| Rect {
                center: (p[0] + p[1]) / 2.0,
                axis: (p[1] - p[0]).normalize(),
                half: Vec2::new(p[0].distance(p[1]), width) / 2.0,
            })
            .collect();
        let mut plots = street_plots(cells, &line, width);
        plots.iter_mut().for_each(|plot| plot.cell = cell_at(plot.rect.center));
        Street { cells, enters, strips, plots }
    }
}

struct Line(Vec<Vec2>);

impl Line {
    fn length(&self) -> f32 {
        self.0.windows(2).map(|p| p[0].distance(p[1])).sum()
    }

    /// The point of the line at a distance from its start.
    fn at(&self, mut distance: f32) -> Vec2 {
        for p in self.0.windows(2) {
            let length = p[0].distance(p[1]);
            if distance <= length {
                return p[0].lerp(p[1], distance / length.max(1e-6));
            }
            distance -= length;
        }
        self.0[self.0.len() - 1]
    }
}

/// Cuts both sides of a street in plots, on two ranks.
fn street_plots(cells: [Hex; 2], line: &Line, street_width: f32) -> Vec<Plot> {
    let length = line.length();
    let [a, b] = cells.map(|cell| [cell.x as i64, cell.y as i64]);
    let mut plots = Vec::new();
    for side in [1, -1] {
        let draw = |i, k| chance(&[a[0], a[1], b[0], b[1], side, i, k]);
        let mut start = draw(0, 9) * 2.0;
        for i in 0.. {
            let r = draw(i, 0);
            let width = 5.4 + 4.2 * r + if r > 0.86 { 5.0 } else { 0.0 };
            let depth = 7.5 + 3.5 * draw(i, 1);
            let front = line.at(start + width * 0.85) - line.at(start + width * 0.15);
            if start >= length || start + width > length + 2.0 || front.length() < 0.5 {
                break;
            }
            let axis = front.normalize();
            let away = -axis.perp() * side as f32;
            // In front of the street as we see it: a step back, not to hide it.
            let back = (away.x + away.y).max(0.0) / std::f32::consts::SQRT_2;
            for rank in [0, 1] {
                let from_line = street_width / 2.0 + 0.6 + depth / 2.0 + back * 2.0 + rank as f32 * (depth + 3.5);
                plots.push(Plot {
                    rect: Rect {
                        center: line.at(start + width / 2.0) + away * from_line,
                        axis,
                        half: Vec2::new(width, depth) / 2.0,
                    },
                    cell: cells[0],
                    key: [rank, a[0], a[1], b[0], b[1], side, i],
                    street_side: side as f32,
                });
            }
            start += width;
        }
    }
    plots
}

/// Plots strewn over a cell, from its centre. They turn like the closest `strips` of street
/// among those that enter the cell: with those of its neighbours too, the houses would
/// depend on streets two cells away.
fn yard_plots(layout: &HexLayout, cell: Hex, strips: &[Rect]) -> impl Iterator<Item = Plot> {
    (0..TRIES).filter_map(move |i| {
        let draw = |k| chance(&[cell.x as i64, cell.y as i64, i, k]);
        let center = Vec2::new(draw(20) - 0.5, draw(21) - 0.5) * 62.0;
        let away = |strip: &&Rect| strip.center.distance_squared(center);
        let closest = strips.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        (layout.world_pos_to_hex(to_world(center)) == Hex::ZERO).then(|| Plot {
            rect: Rect {
                center,
                axis: closest.map_or_else(|| Vec2::from_angle(draw(22) * std::f32::consts::PI), |strip| strip.axis),
                half: Vec2::new(6.0 + 3.5 * draw(23), 5.5 + 2.5 * draw(24)) / 2.0,
            },
            cell,
            key: [2, cell.x as i64, cell.y as i64, 0, 0, 0, i],
            street_side: 1.0,
        })
    })
}

/// The plots of a cell that hinder nothing. A plot gives way to ANY plot that comes before
/// it, even one that was itself refused for another plot: otherwise the answer would depend
/// on cells further and further away. The lands of the buildings hinder as the streets do.
fn free_plots(layout: &HexLayout, streets: &[Street], lands: &[(Hex, Rect)], cell: Hex) -> Vec<Plot> {
    // The offsets are small whatever the place on the map, so the numbers stay exact.
    let layout = &HexLayout { origin: Vec2::ZERO, ..layout.clone() };
    let offset = |to: Hex, from: Hex| to_ground(layout.hex_to_world_pos(to - from));
    let around: Vec<Hex> = cell.range(1).collect();
    let near: Vec<&Street> = streets.iter().filter(|s| s.enters.iter().any(|c| around.contains(c))).collect();
    let strips = |from: Hex, near: &mut dyn Iterator<Item = &&Street>| -> Vec<Rect> {
        near.flat_map(|s| s.strips.iter().map(move |r| r.shifted(offset(s.cells[0], from)))).collect()
    };

    let mut all: Vec<Plot> = Vec::new();
    for street in &near {
        let by = offset(street.cells[0], cell);
        all.extend(street.plots.iter().map(|p| Plot { rect: p.rect.shifted(by), ..*p }));
    }
    for other in around {
        let strips = strips(other, &mut near.iter().filter(|s| s.enters.contains(&other)));
        let by = offset(other, cell);
        all.extend(yard_plots(layout, other, &strips).map(|p| Plot { rect: p.rect.shifted(by), ..p }));
    }
    let mut taken = strips(cell, &mut near.iter());
    let lands = lands.iter().filter(|(on, _)| on.unsigned_distance_to(cell) <= 1);
    taken.extend(lands.map(|(on, land)| land.shifted(offset(*on, cell))));
    all.retain(|p| !taken.iter().any(|strip| p.rect.touches(strip, 0.0)));
    all.iter()
        .filter(|p| p.cell == cell && !all.iter().any(|q| q.key < p.key && p.rect.touches(&q.rect, 0.15)))
        .copied()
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
        .map(|p| (p.chance(seed, 7), p))
        .collect();
    plots.sort_by(|(a, p), (b, q)| (p.rank(), *a).partial_cmp(&(q.rank(), *b)).unwrap());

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
            let draw = |k| plot.chance(seed, k);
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

/// What a cell is built of, and the draw of its houses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub wall: Wall,
    pub roof: Roof,
    pub seed: i64,
}

impl Look {
    /// The server knows neither the materials nor the seed yet. Once it does, this is the only
    /// place to change.
    pub fn of(building: u64, level: usize) -> Self {
        let (wall, roof) = match level {
            ..=3 => (Wall::Wood, Roof::Thatch),
            4..=6 => (Wall::HalfTimber, Roof::Tile),
            7..=9 => (Wall::Sandstone, Roof::Tile),
            _ => (Wall::Limestone, Roof::Slate),
        };
        Look { wall, roof, seed: building as i64 }
    }
}

/// The houses of a cell of level 1 to 12. `streets` are at least those that come near it,
/// and `lands` the ground of the buildings around it, each from the centre of its own cell.
/// `buildable` gets rectangles from the centre of the cell.
pub fn houses(
    layout: &HexLayout,
    streets: &[Street],
    lands: &[(Hex, Rect)],
    cell: Hex,
    level: usize,
    Look { wall, roof, seed }: Look,
    buildable: impl Fn(&Rect) -> bool,
) -> Vec<House> {
    place(free_plots(layout, streets, lands, cell), level, seed, buildable)
        .into_iter()
        .map(|Placed { plot, rect, floors, level }| {
            let draw = |k| plot.chance(0, k);
            let front = match (draw(11) * 4.0) as u32 {
                _ if plot.rank() > 0 || level < 7 => Front::Home,
                0 => Front::Shop,
                1 => Front::Workshop,
                2 => Front::Home,
                _ if level >= 10 => Front::Arcade,
                _ => Front::Shop,
            };
            let (width, depth) = (2.0 * rect.half.x, 2.0 * rect.half.y);
            House {
                center: rect.center,
                angle: rect.axis.to_angle(),
                width,
                depth,
                floors,
                wall,
                roof,
                front,
                ridge: if width > 11.5 && level >= 7 {
                    Ridge::Hipped
                } else if width > depth * 1.15 || draw(12) < 0.6 {
                    Ridge::Along
                } else {
                    Ridge::Gable
                },
                street_side: plot.street_side,
                dormers: if level >= 10 && draw(14) < 0.6 { 2 } else { 0 },
                sign: (front != Front::Home && draw(15) < 0.5).then_some("chope"),
                snow: false,
                ground: [0.0; 3],
                seed: (draw(13) * 1e6) as i64,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::grid::GridCell;
    use shared::constants::{HEX_RATIO, HEX_SIZE};
    use shared::kit::BUILDINGS;
    use shared::land::place as place_building;

    fn layout() -> HexLayout {
        HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE)
    }

    /// Curved streets going at random from cell to cell, near `middle`.
    fn streets(middle: Hex) -> Vec<StreetData> {
        let layout = layout();
        let mut streets: Vec<StreetData> = Vec::new();
        for walk in 0..5 {
            let mut cell = middle;
            for step in 0..5 {
                let draw = |k| chance(&[walk, step, k]);
                let turn = (draw(0) * 6.0) as usize;
                let far = if draw(1) < 0.3 { Hex::NEIGHBORS_COORDS[(turn + 1) % 6] } else { Hex::ZERO };
                let next = cell + Hex::NEIGHBORS_COORDS[turn] + far;
                let cells = if (cell.x, cell.y) < (next.x, next.y) { [cell, next] } else { [next, cell] };
                let [a, b] = cells.map(|c| layout.hex_to_world_pos(c));
                let bend = (a + b) / 2.0 + (b - a).perp() * (draw(2) - 0.5) * 0.4;
                let cells = cells.map(|c| GridCell { q: c.x, r: c.y });
                if streets.iter().all(|s| s.cells != cells) {
                    streets.push(StreetData {
                        cells,
                        points: (0..=8)
                            .map(|i| i as f32 / 8.0)
                            .map(|t| a.lerp(bend, t).lerp(bend.lerp(b, t), t).to_array())
                            .collect(),
                        width: 11.0,
                        paved: false,
                    });
                }
                cell = next;
            }
        }
        streets
    }

    fn cut(streets: &[StreetData]) -> Vec<Street> {
        streets.iter().map(|s| Street::new(&layout(), s)).collect()
    }

    fn all(streets: &[Street], cell: Hex, level: usize) -> Vec<Placed> {
        place(free_plots(&layout(), streets, &[], cell), level, 7, |_| true)
    }

    /// Near the origin, then at the end of a map of 400 km.
    const MIDDLES: [Hex; 2] = [Hex::ZERO, Hex::new(7000, 3500)];

    #[test]
    fn ground_and_world_are_inverse() {
        let p = Vec2::new(12.0, -7.0);
        assert!(to_ground(to_world(p)).distance(p) < 1e-4);
    }

    #[test]
    fn a_cell_depends_only_on_itself_and_its_neighbours() {
        for middle in MIDDLES {
            let streets = cut(&streets(middle));
            for cell in middle.range(4) {
                // The streets of the seven cells, received in another order.
                let mut near: Vec<Street> = cut(&self::streets(middle));
                near.retain(|s| s.enters.iter().any(|c| c.unsigned_distance_to(cell) <= 1));
                near.reverse();
                let (with_all, with_near) = (all(&streets, cell, 12), all(&near, cell, 12));
                assert_eq!(with_all.len(), with_near.len());
                assert!(with_all.iter().zip(&with_near).all(|(a, b)| a.plot == b.plot && a.floors == b.floors));
            }
        }
    }

    #[test]
    fn no_house_goes_when_the_level_rises() {
        for streets in [Vec::new(), cut(&streets(Hex::ZERO))] {
            for cell in Hex::ZERO.range(3) {
                for level in 1..12 {
                    let (before, after) = (all(&streets, cell, level), all(&streets, cell, level + 1));
                    assert!(before.len() <= after.len());
                    for (a, b) in before.iter().zip(&after) {
                        assert_eq!(a.plot, b.plot);
                        assert!(a.level <= b.level);
                    }
                }
            }
        }
    }

    #[test]
    fn no_house_overlaps_another_even_between_cells() {
        for middle in MIDDLES {
            for streets in [Vec::new(), cut(&streets(middle))] {
                let offset = |cell: Hex| to_ground(layout().hex_to_world_pos(cell - middle));
                let houses: Vec<Rect> = middle
                    .range(4)
                    .flat_map(|cell| all(&streets, cell, 12).into_iter().map(move |h| h.rect.shifted(offset(cell))))
                    .collect();
                assert!(houses.len() > 300);
                for (i, a) in houses.iter().enumerate() {
                    assert!(!houses[..i].iter().any(|b| a.touches(b, 0.16)));
                }
                for street in &streets {
                    let by = offset(street.cells[0]);
                    assert!(!street.strips.iter().any(|s| houses.iter().any(|h| h.touches(&s.shifted(by), 0.01))));
                }
            }
        }
    }

    /// `verifier_village` in the reference.
    #[test]
    fn houses_make_way_for_the_buildings() {
        for middle in MIDDLES {
            let streets_data = streets(middle);
            let streets = cut(&streets_data);
            let offset = |cell: Hex| to_ground(layout().hex_to_world_pos(cell - middle));
            let mut kinds: Vec<_> = BUILDINGS.keys().copied().collect();
            kinds.sort_unstable_by_key(|kind| kind.to_id());
            // A building on one cell out of three.
            let built = middle.range(5).filter(|c| (c.x - c.y).rem_euclid(3) == 0);
            let lands: Vec<(Hex, Rect)> = built
                .zip(kinds.iter().cycle())
                .filter_map(|(cell, kind)| {
                    let (place, _) = place_building(&layout(), cell, *kind, &streets_data, |_, _| true)?;
                    Some((cell, place.kept(*kind)))
                })
                .collect();
            let placed: Vec<Rect> = lands.iter().map(|(cell, land)| land.shifted(offset(*cell))).collect();
            assert!(placed.len() > 25);
            for (i, a) in placed.iter().enumerate() {
                assert!(!placed[..i].iter().any(|b| a.touches(b, 0.0)));
            }
            let mut count = [0, 0];
            let mut in_the_way = 0;
            // Houses on every cell, also beside a building as in the reference.
            for cell in middle.range(5) {
                let houses = |lands: &[(Hex, Rect)]| {
                    place(free_plots(&layout(), &streets, lands, cell), 12, 7, |_| true)
                };
                let near: Vec<_> = lands.iter().filter(|(c, _)| c.unsigned_distance_to(cell) <= 1).copied().collect();
                let making_way = houses(&lands);
                count[0] += making_way.len();
                count[1] += houses(&[]).len();
                in_the_way += free_plots(&layout(), &streets, &[], cell)
                    .iter()
                    .filter(|p| placed.iter().any(|land| p.rect.shifted(offset(cell)).touches(land, 0.01)))
                    .count();
                assert!(making_way.iter().map(|h| h.plot).eq(houses(&near).iter().map(|h| h.plot)));
                for house in making_way {
                    let house = house.rect.shifted(offset(cell));
                    assert!(!placed.iter().any(|land| house.touches(land, 0.01)));
                }
            }
            // Many plots are in the way, and most houses find another one.
            assert!(in_the_way > 50 && count[0] * 3 > count[1] * 2, "{in_the_way} {count:?}");
        }
    }

    #[test]
    fn houses_stand_along_the_street_and_face_it() {
        let streets = cut(&streets(Hex::ZERO));
        let along: Vec<Placed> =
            Hex::ZERO.range(4).flat_map(|c| all(&streets, c, 6)).filter(|h| h.plot.rank() == 0).collect();
        assert!(along.len() > 60);
        for street in &streets {
            for plot in &street.plots {
                let toward = plot.rect.axis.perp() * plot.street_side;
                let line = street.strips.iter().map(|s| s.center);
                let closest = line.min_by_key(|p| p.distance_squared(plot.rect.center) as i32).unwrap();
                assert!((closest - plot.rect.center).dot(toward) > 0.0);
            }
        }
    }

    #[test]
    fn cells_house_most_of_their_people() {
        for streets in [Vec::new(), cut(&streets(Hex::ZERO))] {
            for level in 1..=12 {
                let cells: Vec<Hex> = Hex::ZERO.range(4).collect();
                let share = cells.iter().map(|cell| {
                    let houses = all(&streets, *cell, level);
                    let housed: f32 = houses.iter().map(|h| area(&h.rect) * h.floors as f32 / ROOM[level]).sum();
                    (housed / PEOPLE[level]).min(1.0)
                }).sum::<f32>() / cells.len() as f32;
                assert!(share > 0.6, "level {level}: {share}");
            }
        }
    }

    #[test]
    fn a_cell_shows_the_materials_and_the_seed_it_is_given() {
        let cell = |look| houses(&layout(), &[], &[], Hex::ZERO, 8, look, |_| true);
        let look = Look { wall: Wall::Basalt, roof: Roof::Shingle, seed: 1 };
        let (first, second) = (cell(look), cell(Look { seed: 2, ..look }));
        assert!(first.iter().all(|h| h.wall == Wall::Basalt && h.roof == Roof::Shingle));
        let centers = |houses: &[House]| houses.iter().map(|h| h.center).collect::<Vec<_>>();
        assert_eq!(centers(&first), centers(&cell(look)));
        assert_ne!(centers(&first), centers(&second));
    }

    #[test]
    fn refused_ground_stays_empty() {
        let houses = houses(&layout(), &[], &[], Hex::ZERO, 12, Look::of(7, 12), |r| r.center.x > 0.0);
        assert!(!houses.is_empty() && houses.iter().all(|h| h.center.x > 0.0));
    }
}
