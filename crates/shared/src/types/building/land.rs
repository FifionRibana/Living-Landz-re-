//! Where a building stands in its cell: against a street, its front towards it. The server
//! chooses once, with room for the largest size, and keeps the answer.
//! Port of `placer` in docs/batiments/reference/batiment.py.
//!
//! Lengths are in metres on the ground, from the centre of the cell.

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use bincode::{Decode, Encode};
use hexx::{Hex, HexLayout};
use serde::{Deserialize, Serialize};

use super::BuildingTypeEnum;
use super::kit::{BUILDINGS, Manner, PieceKind, pieces};
use crate::constants::METRES_PER_UNIT;
use crate::grid::GridCell;
use crate::ground::{chance, in_water, to_ground, to_world};
use crate::{StreetData, TerrainChunkSdfData};

/// Between a street and a land.
const MARGIN: f32 = 0.7;
/// How much the edge of a land may go over what is around, both sides together.
const SLACK: f32 = 0.4;
/// Metres between two places tried along a street.
const STEP: f32 = 2.0;
/// How much further a place that is not against a street seems.
const AWAY: f32 = 30.0;

/// A rectangle on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub center: Vec2,
    pub axis: Vec2,
    pub half: Vec2,
}

impl Rect {
    pub fn shifted(self, by: Vec2) -> Rect {
        Rect { center: self.center + by, ..self }
    }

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

/// The land of a building: its origin is in the middle of the edge along the street.
#[derive(Clone, Copy, Debug)]
pub struct Land {
    /// Metres on the ground.
    pub origin: Vec2,
    /// Of the street, in radians.
    pub angle: f32,
    /// The side of the street it is on: 1 or -1.
    pub side: f32,
}

impl Land {
    pub fn turn(&self, x: f32, y: f32) -> Vec2 {
        let u = Vec2::from_angle(self.angle);
        u * x + u.perp() * self.side * y
    }

    pub fn at(&self, x: f32, y: f32) -> Vec2 {
        self.origin + self.turn(x, y)
    }

    pub fn rect(&self, x: f32, y: f32, width: f32, depth: f32) -> Rect {
        Rect {
            center: self.at(x, y),
            axis: Vec2::from_angle(self.angle),
            half: Vec2::new(width, depth) / 2.0,
        }
    }
}

/// Where a building stands, as the server remembers it.
#[derive(Clone, Copy, Debug, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct Place {
    /// The origin of its land.
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub side: i8,
    /// The largest size there is room for, from 1 to 3; 0 for the main body alone.
    pub largest: u8,
}

impl Place {
    pub fn land(&self) -> Land {
        Land { origin: Vec2::new(self.x, self.y), angle: self.angle, side: self.side.into() }
    }

    /// The ground kept for the building, up to its largest size.
    pub fn kept(&self, kind: BuildingTypeEnum) -> Rect {
        let extent = Extent::of(kind, self.largest.into());
        self.land().rect(extent.middle, extent.depth / 2.0, extent.width - SLACK, extent.depth - SLACK)
    }

    /// In the middle of the cell whatever is there: only for a building that has no other place.
    pub fn anyhow(kind: BuildingTypeEnum, cell: Hex) -> Self {
        let angle = chance(&[cell.x.into(), cell.y.into(), 0, 50]) * PI;
        let land = Land { origin: Vec2::ZERO, angle, side: 1.0 };
        let origin = land.at(0.0, -Extent::of(kind, 0).depth / 2.0);
        Place { x: origin.x, y: origin.y, angle, side: 1, largest: 0 }
    }
}

/// The ground a building takes, yards and fences too. It starts at the street.
struct Extent {
    /// Of its width, along the street.
    middle: f32,
    width: f32,
    depth: f32,
}

impl Extent {
    fn of(kind: BuildingTypeEnum, size: usize) -> Self {
        let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
        for piece in pieces(kind, size).filter(|p| p.kind != PieceKind::Sails) {
            let (center, half) = (Vec2::new(piece.x, piece.y), piece.footprint() / 2.0);
            let corners = [center - half, center + half];
            let points = piece.points.iter().map(|p| Vec2::from(*p));
            let fence = piece.kind == PieceKind::Fence;
            for p in points.chain(corners.into_iter().filter(|_| !fence)) {
                (low, high) = (low.min(p), high.max(p));
            }
        }
        Extent { middle: (low.x + high.x) / 2.0, width: high.x - low.x, depth: high.y }
    }
}

/// A street around a cell, as straight pieces from its centre.
pub fn strips(center: Vec2, street: &StreetData) -> impl Iterator<Item = Rect> {
    let half_width = street.width * METRES_PER_UNIT / 2.0;
    let points = street.points.windows(2);
    let ends = points.map(move |p| [p[0], p[1]].map(|p| to_ground(Vec2::from(p) - center)));
    ends.filter(|[a, b]| a.distance(*b) > 0.1).map(move |[a, b]| Rect {
        center: (a + b) / 2.0,
        axis: (b - a).normalize(),
        half: Vec2::new(a.distance(b) / 2.0, half_width),
    })
}

/// The place of a new building, chosen by the server and foretold by the client: a quay wants
/// its back in the water, the others can only stand on dry land. Nothing for a dwelling, and an
/// error when there is no room. `streets` and `shores` are those of the chunk of the cell.
pub fn choose(
    layout: &HexLayout,
    cell: &GridCell,
    kind: BuildingTypeEnum,
    streets: &[StreetData],
    shores: &[TerrainChunkSdfData],
) -> Result<Option<(Place, bool)>, NoRoom> {
    let chunk = cell.to_chunk_id(layout);
    let center = layout.hex_to_world_pos(cell.to_hex());
    let wet = |p: Vec2| in_water(shores, &chunk, center + to_world(p));
    let Some(building) = BUILDINGS.get(&kind) else {
        return if wet(Vec2::ZERO) { Err(NoRoom::Water) } else { Ok(None) };
    };
    let on_water = building.manner == Manner::Water;
    let suits = |front: [Vec2; 2], back: [Vec2; 2]| {
        let dry_front = !front.into_iter().any(wet);
        dry_front && back.into_iter().all(|p| wet(p) == on_water)
    };
    match place(layout, cell.to_hex(), kind, streets, suits) {
        Some((_, false)) if !on_water => Err(NoRoom::Water),
        found => found.map(Some).ok_or(NoRoom::Streets),
    }
}

/// Why a cell has no room for a building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoRoom {
    /// The streets leave none.
    Streets,
    /// It has no dry land where the building would hold.
    Water,
}

/// The best place of a cell for a building: against a street, the closest to the centre, whole
/// in the cell and on no street. The largest size first, then smaller ones. `streets` are at
/// least those that come near the cell. `suits` says which land is good for the building, from
/// its corners in front, then at the back: when none is, any other will do. Nothing if even the
/// main body has no room. Also says whether the land is good.
pub fn place(
    layout: &HexLayout,
    cell: Hex,
    kind: BuildingTypeEnum,
    streets: &[StreetData],
    suits: impl Fn([Vec2; 2], [Vec2; 2]) -> bool,
) -> Option<(Place, bool)> {
    let center = layout.hex_to_world_pos(cell);
    // The offsets are small whatever the place on the map, so the numbers stay exact.
    let layout = HexLayout { origin: Vec2::ZERO, ..layout.clone() };
    // A corner may be right on the edge of the cell.
    let inside = |p: Vec2| layout.world_pos_to_hex(to_world(p * 0.9999)) == Hex::ZERO;
    let strips: Vec<Rect> = streets.iter().flat_map(|street| strips(center, street)).collect();
    let near: Vec<&Rect> = strips.iter().filter(|strip| inside(strip.center)).collect();

    let best = |size: usize, suits: &dyn Fn([Vec2; 2], [Vec2; 2]) -> bool| {
        let extent = Extent::of(kind, size);
        let best: Cell<Option<(f32, Place)>> = Cell::new(None);
        // `front`: the middle of the edge along the street.
        let attempt = |front: Vec2, angle: f32, side: f32, away: f32| {
            let land = Land { origin: front, angle, side };
            let rect = land.rect(0.0, extent.depth / 2.0, extent.width - SLACK, extent.depth - SLACK);
            let far = rect.center.length() + away;
            if best.get().is_some_and(|(least, _)| far >= least) {
                return;
            }
            let whole = [0.0, 0.25, 0.5, 0.75, 1.0].iter().all(|x| {
                [0.0, 0.5, 1.0].iter().all(|y| inside(land.at((x - 0.5) * extent.width, y * extent.depth)))
            });
            let ends = |y: f32| [-0.5, 0.5].map(|x| land.at(x * extent.width, y));
            if !whole
                || strips.iter().any(|strip| rect.touches(strip, 0.001))
                || !suits(ends(0.0), ends(extent.depth))
            {
                return;
            }
            let origin = land.at(-extent.middle, 0.0);
            let place = Place { x: origin.x, y: origin.y, angle, side: side as i8, largest: size as u8 };
            best.set(Some((far, place)));
        };
        for strip in &near {
            let steps = (2.0 * strip.half.x / STEP).floor().max(1.0);
            for i in 0..steps as usize {
                let s = ((i as f32 + 0.5) / steps - 0.5) * 2.0 * strip.half.x;
                for side in [1.0, -1.0] {
                    let away = strip.axis.perp() * side * (strip.half.y + MARGIN);
                    attempt(strip.center + strip.axis * s + away, strip.axis.to_angle(), side, 0.0);
                }
            }
        }
        if best.get().is_some() {
            return best.get();
        }
        // No street, or no room against it.
        for i in 0..48 {
            let angle = match near.first() {
                Some(strip) => strip.axis.to_angle() + (i % 2) as f32 * FRAC_PI_2,
                None => (chance(&[cell.x.into(), cell.y.into(), 0, 50]) + i as f32 / 48.0) * PI,
            };
            let side = if i % 4 < 2 { 1.0 } else { -1.0 };
            for (x, y) in AROUND {
                let land = Land { origin: Vec2::new(x, y), angle, side };
                attempt(land.at(0.0, -extent.depth / 2.0), angle, side, AWAY);
            }
            if best.get().is_some() {
                return best.get();
            }
        }
        None
    };
    let any = |suits: &dyn Fn([Vec2; 2], [Vec2; 2]) -> bool| (0..=3).rev().find_map(|size| best(size, suits));
    let good = any(&suits).map(|(_, place)| (place, true));
    good.or_else(|| any(&|_, _| true).map(|(_, place)| (place, false)))
}

/// Tried from the centre of a cell when a building is not against a street.
const AROUND: [(f32, f32); 9] = [
    (0.0, 0.0),
    (5.0, 0.0),
    (-5.0, 0.0),
    (0.0, 5.0),
    (0.0, -5.0),
    (8.0, 8.0),
    (-8.0, -8.0),
    (8.0, -8.0),
    (-8.0, 8.0),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{HEX_RATIO, HEX_SIZE};

    /// Made by `placer` in docs/batiments/reference, with the cells and the streets of the game.
    const REFERENCE: &str = include_str!("places.json");

    #[derive(serde::Deserialize)]
    struct Reference {
        streets: Vec<Vec<Vec2>>,
        cells: Vec<Expected>,
        ids: Vec<i16>,
    }

    #[derive(serde::Deserialize)]
    struct Expected {
        center: Vec2,
        /// Size, then distance to the centre, of each building; -1 when there is no room.
        places: Vec<(i32, f32)>,
    }

    fn layout() -> HexLayout {
        HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE)
    }

    fn reference() -> (Reference, Vec<StreetData>) {
        let reference: Reference = serde_json::from_str(REFERENCE).unwrap();
        let street = |points: &Vec<Vec2>| StreetData {
            cells: [GridCell { q: 0, r: 0 }; 2],
            points: points.iter().map(|p| to_world(*p).to_array()).collect(),
            width: 11.0,
            paved: false,
        };
        let streets = reference.streets.iter().map(street).collect();
        (reference, streets)
    }

    #[test]
    fn places_are_those_of_the_reference() {
        let (reference, streets) = reference();
        for cell in &reference.cells {
            let hex = layout().world_pos_to_hex(to_world(cell.center));
            for (id, (size, far)) in reference.ids.iter().zip(&cell.places) {
                let kind = BuildingTypeEnum::from_id(*id).unwrap();
                let place = place(&layout(), hex, kind, &streets, |_, _| true).map(|(place, _)| place);
                assert_eq!(place.map_or(-1, |p| p.largest.into()), *size, "{kind:?} on {hex:?}");
                if let Some(place) = place {
                    let found = place.kept(kind).center.length();
                    assert!((found - far).abs() < 0.05, "{kind:?} on {hex:?}: {found}, not {far}");
                }
            }
        }
    }

    #[test]
    fn a_land_is_whole_in_its_cell_and_on_no_street() {
        let (reference, streets) = reference();
        for cell in &reference.cells {
            let hex = layout().world_pos_to_hex(to_world(cell.center));
            let center = layout().hex_to_world_pos(hex);
            for kind in BUILDINGS.keys() {
                let Some((place, _)) = place(&layout(), hex, *kind, &streets, |_, _| true) else { continue };
                let kept = place.kept(*kind);
                for corner in kept.corners(0.0) {
                    assert_eq!(layout().world_pos_to_hex(center + to_world(corner)), hex, "{kind:?}");
                }
                assert!(!streets.iter().flat_map(|s| strips(center, s)).any(|s| kept.touches(&s, 0.002)));
            }
        }
    }

    #[test]
    fn a_place_is_the_same_far_from_the_origin() {
        let (near, far) = (Hex::new(3, 2), Hex::new(7000, 3500));
        let [a, b] = [near, far].map(|cell| {
            let middle = layout().hex_to_world_pos(cell);
            let points = [Vec2::new(-60.0, 0.0), Vec2::ZERO, Vec2::new(50.0, 30.0)];
            let street = StreetData {
                cells: [GridCell { q: 0, r: 0 }; 2],
                points: points.map(|p| (middle + p).to_array()).to_vec(),
                width: 11.0,
                paved: false,
            };
            place(&layout(), cell, BuildingTypeEnum::Forge, &[street], |_, _| true).unwrap().0
        });
        assert_eq!(a.largest, b.largest);
        assert!(Vec2::new(a.x, a.y).distance(Vec2::new(b.x, b.y)) < 0.1, "{a:?} {b:?}");
    }

    #[test]
    fn only_a_quay_stands_on_water() {
        let shores = |value| [TerrainChunkSdfData { resolution: 2, values: vec![value; 4] }];
        let on = |kind, value| choose(&layout(), &GridCell { q: 0, r: 0 }, kind, &[], &shores(value));
        for kind in BuildingTypeEnum::iter().filter(|kind| kind.is_buildable()) {
            let quay = matches!(kind, BuildingTypeEnum::QuaiPeche | BuildingTypeEnum::QuaiPort);
            assert_eq!(on(kind, 0).err(), (!quay).then_some(NoRoom::Water), "{kind:?}");
            assert!(on(kind, 255).is_ok(), "{kind:?}");
        }
    }

    #[test]
    fn good_ground_comes_before_size() {
        let place = |suits: &dyn Fn([Vec2; 2], [Vec2; 2]) -> bool| {
            place(&layout(), Hex::ZERO, BuildingTypeEnum::Forge, &[], suits).unwrap().0
        };
        assert_eq!(place(&|_, _| true).largest, 3);
        // Only a small one is far enough from the bad ground.
        let small = place(&|front, back| front[0].distance(back[1]) < 20.0);
        assert!(small.largest < 3);
        // No ground is good: as if all were.
        assert_eq!(place(&|_, _| false), place(&|_, _| true));
    }
}
