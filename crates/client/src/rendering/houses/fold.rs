//! Folds one house: from its description to its triangles, without the world.
//! Port of docs/maisons/reference/maison.py; the order of the faces matters.
//!
//! On the ground, in metres: x goes to the bottom right of the screen, y to the bottom
//! left, z up.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use shared::constants::METRES_PER_UNIT;
use shared::ground::{chance, to_world};
use shared::kit::{Front, Rgb, Ridge, Roof, Wall};
use shared::land::Rect;

use super::atlas::{size, uv};

const BAY: f32 = 2.5;
const GROUND_FLOOR: f32 = 3.0;
const FLOOR: f32 = 2.7;
/// How far the roof goes past the walls.
const EAVE: f32 = 0.45;
const CHIMNEY: Rgb = [143.0 / 255.0, 122.0 / 255.0, 104.0 / 255.0];

#[derive(Clone, Copy, Debug)]
pub struct House {
    /// Metres on the ground.
    pub center: Vec2,
    /// Of the street, in radians.
    pub angle: f32,
    /// Along the street.
    pub width: f32,
    pub depth: f32,
    pub floors: u32,
    pub wall: Wall,
    pub roof: Roof,
    pub front: Front,
    pub ridge: Ridge,
    /// The side the street is on: 1 or -1.
    pub street_side: f32,
    pub dormers: u32,
    pub sign: Option<&'static str>,
    pub snow: bool,
    /// The biomes under it, see `biome_at`.
    pub ground: [f32; 3],
    pub seed: i64,
}

impl House {
    /// The ground it stands on.
    pub fn foot(&self) -> Rect {
        Rect {
            center: self.center,
            axis: Vec2::from_angle(self.angle),
            half: Vec2::new(self.width, self.depth) / 2.0,
        }
    }

    /// Up to the top of its walls.
    pub fn walls_height(&self) -> f32 {
        GROUND_FLOOR + FLOOR * (self.floors - 1) as f32
    }

    pub fn shadow(&self) -> Shadow {
        Shadow { foot: self.foot(), height: self.walls_height() + 2.0 }
    }
}

/// How the shader matches a face to the ground, in the alpha of its colour.
#[derive(Clone, Copy)]
pub(super) enum Paint {
    /// Keeps its colours: signs and awnings.
    Own = 0,
    Plain = 1,
    /// Its lit windows keep theirs.
    Wall = 2,
}

/// Triangles of many houses. Positions are in metres on the ground.
#[derive(Default)]
pub struct Fold {
    /// Whether snow lies on the roofs of the buildings. A house has its own word.
    pub snow: bool,
    positions: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    grounds: Vec<[f32; 3]>,
    /// Only for the sails that turn, see house.wgsl. Nothing otherwise.
    turning: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

/// The snow where the atlas has no piece for it.
pub(super) const SNOW: [f32; 3] = [0.86, 0.88, 0.92];

/// The numbers a house draws, one after the other.
struct Draws {
    seed: i64,
    count: i64,
}

impl Draws {
    fn next(&mut self) -> f32 {
        self.count += 1;
        chance(&[self.seed, self.count - 1])
    }
    fn within(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }
    /// From 0 to n - 1.
    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n - 1)
    }
}

/// The light comes from the top left: a face turned to the left is bright.
pub(super) fn light(n: Vec2, base: f32, swing: f32, low: f32) -> f32 {
    (base + swing * (n.y - n.x)).clamp(low, 1.08)
}

pub(super) fn wall_light(n: Vec2) -> f32 {
    light(n, 0.9, 0.15, 0.7)
}

pub(super) fn scaled(color: [f32; 3], k: f32) -> [f32; 3] {
    color.map(|c| c * k)
}

/// Whether a vertical face turned to `n` is seen.
pub(super) fn seen(n: Vec2) -> bool {
    n.x + n.y > 0.02
}

/// Along a face turned to `n`, from its left to its right on the screen.
pub(super) fn along(n: Vec2) -> Vec2 {
    Vec2::new(n.y, -n.x)
}

pub(super) fn side(n: Vec2) -> &'static str {
    if n.y >= n.x { "g" } else { "d" }
}

impl Fold {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// A flat convex face.
    pub(super) fn face(&mut self, points: &[Vec3], uvs: &[[f32; 2]], shades: &[[f32; 3]], paint: Paint) {
        let first = self.positions.len() as u32;
        self.positions.extend_from_slice(points);
        self.uvs.extend_from_slice(uvs);
        // The light was set by eye on sRGB colours; the shader multiplies linear ones.
        self.colors.extend(shades.iter().map(|[r, g, b]| {
            Color::srgb(*r, *g, *b).to_linear().with_alpha(paint as u8 as f32 / 2.0).to_f32_array()
        }));
        for i in 1..points.len() as u32 - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }

    /// A face that turns around a hub, along `t` and up. `from_hub`: its corners, in metres.
    pub(super) fn turning_face(&mut self, hub: Vec3, t: Vec2, from_hub: &[Vec2], uvs: &[[f32; 2]]) {
        let points: Vec<Vec3> = from_hub.iter().map(|p| hub + (t * p.x).extend(p.y)).collect();
        self.face(&points, uvs, &vec![[1.0; 3]; points.len()], Paint::Wall);
        let along = to_world(t) * METRES_PER_UNIT;
        self.turning.extend(from_hub.iter().map(|p| {
            let p = *p / METRES_PER_UNIT;
            [p.x, p.y, along.x, along.y]
        }));
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// A face of one colour, from the white piece of the atlas.
    pub(super) fn plain(&mut self, points: &[Vec3], color: [f32; 3]) {
        let n = points.len();
        self.face(points, &vec![uv("uni", 1.0, 1.0); n], &vec![color; n], Paint::Plain);
    }

    /// Part of a piece, from `a` to `b` metres and over its whole height, on four points
    /// that start at the bottom left.
    fn piece(&mut self, name: &str, a: f32, b: f32, points: [Vec3; 4], shade: f32) {
        let height = size(name).1;
        let uvs = [uv(name, a, 0.0), uv(name, b, 0.0), uv(name, b, height), uv(name, a, height)];
        let paint = match name.split('/').next() {
            Some("auvent" | "enseigne") => Paint::Own,
            _ => Paint::Wall,
        };
        self.face(&points, &uvs, &[[shade; 3]; 4], paint);
    }

    pub fn house(&mut self, house: &House) {
        let mut draws = Draws { seed: house.seed, count: 0 };
        let u = Vec2::from_angle(house.angle);
        let v = u.perp();
        let tint = draws.within(0.95, 1.05);
        let walls_height = house.walls_height();
        let hipped = house.ridge == Ridge::Hipped;
        let ridge_on_street =
            house.ridge == Ridge::Along || (hipped && house.width >= house.depth);
        // The ridge goes along `a`; the roof falls along `b`, over `half`.
        let (a, b, length, half) = if ridge_on_street {
            (u, v, house.width, house.depth / 2.0)
        } else {
            (v, u, house.depth, house.width / 2.0)
        };
        let shape = Shape {
            a,
            half,
            walls_height,
            rise: half * house.roof.slope(),
            tint,
        };

        for (n, width, depth, on_street) in [
            (v, house.width, house.depth, house.street_side > 0.0),
            (-v, house.width, house.depth, house.street_side < 0.0),
            (u, house.depth, house.width, false),
            (-u, house.depth, house.width, false),
        ] {
            if seen(n) {
                self.wall(house, &shape, &mut draws, n, width, depth, on_street);
            }
        }

        let sheet = format!(
            "toit/{}/{}{}",
            house.roof.piece(),
            draws.below(2),
            if house.snow { "/neige" } else { "" }
        );
        for n in [b, -b] {
            let inset = if hipped { half } else { 0.0 };
            self.slope(house, &shape, &sheet, n, length, inset, half);
        }
        if hipped {
            for n in [a, -a] {
                self.slope(house, &shape, &sheet, n, 2.0 * half, half, length / 2.0);
            }
        }

        if house.floors > 1 {
            let room = length - if hipped { 2.0 * half } else { 0.0 };
            let foot = house.center + a * draws.within(-0.3, 0.3) * room;
            self.chimney(foot, u, v, walls_height + shape.rise);
        }
        self.stand_on(house.ground);
    }

    pub fn new(snow: bool) -> Self {
        Fold { snow, ..default() }
    }

    /// The ground under all that was folded since the last call.
    pub(super) fn stand_on(&mut self, ground: [f32; 3]) {
        self.grounds.resize(self.positions.len(), ground);
    }

    /// Position in metres, place in the atlas in pixels, colour: their means over the
    /// vertices, whose weight goes from 1 to 7 so that their order counts.
    #[cfg(test)]
    pub(super) fn weighted_means(&self) -> [f32; 8] {
        let (mut sums, mut weights) = ([0.0_f64; 8], 0.0);
        for (i, p) in self.positions.iter().enumerate() {
            let weight = (1 + i % 7) as f64;
            let [u, v] = self.uvs[i].map(|x| x * 2048.0);
            let [r, g, b, _] = self.colors[i];
            let color = Color::linear_rgb(r, g, b).to_srgba();
            let values = [p.x, p.y, p.z, u, v, color.red, color.green, color.blue];
            for (sum, value) in sums.iter_mut().zip(values) {
                *sum += weight * value as f64;
            }
            weights += weight;
        }
        sums.map(|sum| (sum / f64::max(weights, 1.0)) as f32)
    }

    /// Water in place of the last face.
    pub(super) fn repaint_last(&mut self, name: &str) {
        let (first, (wide, high)) = (self.positions.len() - 4, size(name));
        let corners = [(0.0, 0.0), (wide, 0.0), (wide, high), (0.0, high)];
        for (i, (a, b)) in corners.into_iter().enumerate() {
            self.uvs[first + i] = uv(name, a, b);
            self.colors[first + i][..3].fill(1.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn wall(
        &mut self,
        house: &House,
        shape: &Shape,
        draws: &mut Draws,
        n: Vec2,
        width: f32,
        depth: f32,
        on_street: bool,
    ) {
        let t = along(n);
        let side = side(n);
        let wall = house.wall.piece();
        let shade = wall_light(n) * shape.tint;
        let corner = house.center + n * depth / 2.0 - t * width / 2.0;
        // `s` metres along the wall, `z` up, `out` in front of it.
        let at = |s: f32, z: f32, out: f32| (corner + t * s + n * out).extend(z);
        let flat = |s0: f32, s1: f32, z0: f32, z1: f32| {
            [at(s0, z0, 0.0), at(s1, z0, 0.0), at(s1, z1, 0.0), at(s0, z1, 0.0)]
        };

        let bays = ((width / BAY).round_ties_even() as usize).clamp(1, 7);
        let bay = width / bays as f32;
        let gable = house.ridge != Ridge::Hipped && n.dot(shape.a).abs() > 0.5;

        // Bays `from` to `to` in one rectangle, cut at the edge of a bay.
        let band = |fold: &mut Self, draws: &mut Draws, name: &str, from: usize, to: usize, z0, z1| {
            if from < to {
                let first = draws.below(8 - bays);
                fold.piece(
                    name,
                    (first + from) as f32 * BAY,
                    (first + to) as f32 * BAY,
                    flat(from as f32 * bay, to as f32 * bay, z0, z1),
                    shade,
                );
            }
        };

        let single = house.floors == 1;
        // The roof casts its shadow on the last floor.
        let shadow = if single && !gable { "_t" } else { "" };
        let low = if single && house.wall == Wall::HalfTimber { "etage" } else { "rez" };
        let ground = format!("{wall}/{low}{shadow}/{side}");
        // Bays taken by the piece on the street.
        let mut taken = 0;
        let front = match house.front {
            _ if !on_street => {
                let blind = single && matches!(house.wall, Wall::Wood | Wall::HalfTimber);
                let name = if blind { format!("{wall}/plein/{side}") } else { ground.clone() };
                band(self, draws, &name, 0, bays, 0.0, GROUND_FLOOR);
                None
            }
            Front::Home => {
                let door = draws.below(bays);
                band(self, draws, &ground, 0, door, 0.0, GROUND_FLOOR);
                let name = format!("{wall}/porte/{side}");
                let points = flat(door as f32 * bay, (door + 1) as f32 * bay, 0.0, GROUND_FLOOR);
                self.piece(&name, 0.0, size(&name).0, points, shade);
                band(self, draws, &ground, door + 1, bays, 0.0, GROUND_FLOOR);
                None
            }
            Front::Arcade => {
                let arches = (width / 3.5).round_ties_even().clamp(1.0, 5.0);
                let name = format!("{wall}/arcade/{side}");
                self.piece(&name, 0.0, arches * 3.5, flat(0.0, width, 0.0, GROUND_FLOOR), shade);
                None
            }
            Front::Shop => Some("boutique"),
            Front::Workshop => Some("atelier"),
            Front::Passage => Some("passage"),
            Front::Shed => Some("remise"),
        };
        if let Some(front) = front {
            let name = format!("{wall}/{front}/{side}");
            let piece_width = size(&name).0;
            taken = ((piece_width / bay).round_ties_even() as usize).clamp(1, bays);
            let points = flat(0.0, taken as f32 * bay, 0.0, GROUND_FLOOR);
            self.piece(&name, 0.0, piece_width, points, shade);
            band(self, draws, &ground, taken, bays, 0.0, GROUND_FLOOR);
        }

        for floor in 1..house.floors {
            let windows = on_street || floor % 2 == 1;
            let kind = match (windows, floor == house.floors - 1 && !gable) {
                (true, true) => "etage_t",
                (true, false) => "etage",
                _ => "plein",
            };
            let z = GROUND_FLOOR + FLOOR * (floor - 1) as f32;
            band(self, draws, &format!("{wall}/{kind}/{side}"), 0, bays, z, z + FLOOR);
        }

        if gable {
            let name = format!("{wall}/pignon/{side}");
            let z = shape.walls_height;
            self.face(
                &[at(0.0, z, 0.0), at(width, z, 0.0), at(width / 2.0, z + shape.rise, 0.0)],
                &[uv(&name, 0.0, 0.0), uv(&name, 8.0, 0.0), uv(&name, 4.0, 6.0)],
                &[[shade; 3]; 3],
                Paint::Wall,
            );
        }
        if on_street && house.front == Front::Shop {
            let name = format!("auvent/{}", draws.below(5));
            let end = taken as f32 * bay - 0.3;
            let points = [at(0.3, 2.05, 1.5), at(end, 2.05, 1.5), at(end, 2.85, 0.0), at(0.3, 2.85, 0.0)];
            self.piece(&name, 0.0, size(&name).0, points, shade * 1.06);
        }
        if let (true, Some(sign)) = (on_street, house.sign) {
            let name = format!("enseigne/{sign}");
            let s = width - 0.5;
            let top = shape.walls_height.min(4.7);
            let points = [at(s, top - 1.9, 0.3), at(s, top - 1.9, 2.2), at(s, top, 2.2), at(s, top, 0.3)];
            self.piece(&name, 0.0, size(&name).0, points, 1.0);
        }
    }

    /// One slope of the roof, falling towards `n`. `eave` is its length at the bottom,
    /// `inset` what the ridge loses at each end, `reach` from the centre to the wall.
    #[allow(clippy::too_many_arguments)]
    fn slope(
        &mut self,
        house: &House,
        shape: &Shape,
        sheet: &str,
        n: Vec2,
        eave: f32,
        inset: f32,
        reach: f32,
    ) {
        let (rise, half) = (shape.rise, shape.half);
        // Seen from behind or by its edge.
        if rise * (n.x + n.y) + half <= 0.02 {
            return;
        }
        let t = along(n);
        let shade = light(n, 0.92, 0.14, 0.74) * shape.tint;
        let run = half.hypot(rise);
        let top = shape.walls_height + rise;
        let out = reach + EAVE * half / run;
        let bottom = shape.walls_height - EAVE * rise / run;
        let back = reach - half;
        let at = |s: f32, out: f32, z: f32| (house.center + n * out + t * s).extend(z);
        let low = eave / 2.0 + EAVE;
        let high = if inset > 0.0 { eave / 2.0 - inset } else { low };
        let length = run + EAVE;

        // Shrink the piece's cut when the slope is larger than the piece.
        let fit = (18.4 / (2.0 * low)).min(9.3 / length).min(1.0);
        let cut = |x: f32, z: f32| uv(sheet, 0.1 + x * fit, z * fit);
        let mut points = vec![at(-low, out, bottom), at(low, out, bottom), at(high, back, top)];
        let mut uvs = vec![cut(0.0, 0.0), cut(2.0 * low, 0.0), cut(low + high, length)];
        let pointed = high <= 0.05;
        if !pointed {
            points.push(at(-high, back, top));
            uvs.push(cut(low - high, length));
        }
        let (dark, bright) = ([shade * 0.93; 3], [shade * 1.08; 3]);
        self.face(&points, &uvs, &[dark, dark, bright, bright][..points.len()], Paint::Plain);

        let edge = scaled(house.roof.color(), 0.62 * shape.tint);
        self.plain(
            &[
                at(-low, out, bottom - 0.24),
                at(low, out, bottom - 0.24),
                at(low, out, bottom),
                at(-low, out, bottom),
            ],
            scaled(edge, shade),
        );
        if !pointed {
            let z = top - 0.28 * rise / half;
            let color = if house.snow { SNOW } else { scaled(edge, 1.25 * shade) };
            self.plain(
                &[
                    at(-high, back + 0.28, z),
                    at(high, back + 0.28, z),
                    at(high, back, top + 0.06),
                    at(-high, back, top + 0.06),
                ],
                color,
            );
        }

        let room = eave - 2.0 * inset;
        if n.x + n.y > 0.1 && !house.snow && room > 2.4 * house.dormers as f32 {
            for i in 0..house.dormers {
                let s = room * ((i as f32 + 0.5) / house.dormers as f32 - 0.5);
                self.dormer(house, shape, n, s, back + half * 0.72);
            }
        }
    }

    /// `s` along the slope, `q` from the centre of the house to its window.
    fn dormer(&mut self, house: &House, shape: &Shape, n: Vec2, s: f32, q: f32) {
        const HALF: f32 = 0.8;
        let t = along(n);
        let at = |s: f32, out: f32, z: f32| (house.center + n * out + t * s).extend(z);
        let z = shape.walls_height + shape.rise * (1.0 - 0.72);
        let slope = shape.rise / shape.half;
        let shade = wall_light(n) * shape.tint;
        let roof = scaled(house.roof.color(), 1.25);

        let name = format!("lucarne/{}", side(n));
        let window = [
            at(s - HALF, q, z),
            at(s + HALF, q, z),
            at(s + HALF, q, z + 1.3),
            at(s - HALF, q, z + 1.3),
        ];
        self.piece(&name, 0.0, size(&name).0, window, shade);
        self.plain(
            &[at(s - HALF, q, z + 1.3), at(s + HALF, q, z + 1.3), at(s, q, z + 2.1)],
            scaled(house.wall.color(), shade),
        );
        for end in [-1.0, 1.0] {
            let n = t * end;
            let edge = s + end * (HALF + 0.12);
            self.plain(
                &[
                    at(edge, q + 0.15, z + 1.2),
                    at(s, q + 0.15, z + 2.15),
                    at(s, q - 2.15 / slope, z + 2.15),
                    at(edge, q - 1.2 / slope, z + 1.2),
                ],
                scaled(roof, light(n, 0.94, 0.16, 0.7)),
            );
            if seen(n) {
                let s = s + end * HALF;
                self.plain(
                    &[at(s, q, z), at(s, q, z + 1.3), at(s, q - 1.3 / slope, z + 1.3)],
                    scaled(house.wall.color(), wall_light(n) * shape.tint * 0.92),
                );
            }
        }
    }

    fn chimney(&mut self, foot: Vec2, u: Vec2, v: Vec2, top: f32) {
        const HALF: f32 = 0.45;
        for n in [u, -u, v, -v] {
            if seen(n) {
                let t = along(n);
                let at = |s: f32, z: f32| (foot + n * HALF + t * s).extend(z);
                self.plain(
                    &[
                        at(-HALF, top - 0.9),
                        at(HALF, top - 0.9),
                        at(HALF, top + 1.3),
                        at(-HALF, top + 1.3),
                    ],
                    scaled(CHIMNEY, wall_light(n)),
                );
            }
        }
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(i, j)| (foot + (u * i + v * j) * HALF).extend(top + 1.3));
        self.plain(&corners, scaled(CHIMNEY, 0.42));
    }

    /// The mesh, in world units, for the house shader: z is minus the height, so that
    /// y + z is where the ground under the vertex is.
    pub fn into_mesh(self) -> Mesh {
        let positions: Vec<[f32; 3]> = self
            .positions
            .iter()
            .map(|p| {
                let (ground, height) = (to_world(p.truncate()), p.z / METRES_PER_UNIT);
                [ground.x, ground.y + height, -height]
            })
            .collect();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            // Not a normal: a flat map has no use for one, and the ground needs a place.
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.grounds)
            .with_inserted_indices(Indices::U32(self.indices));
        if self.turning.is_empty() {
            return mesh;
        }
        mesh.with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.turning)
    }
}

/// What casts a shadow: its foot, in metres, and its height.
#[derive(Clone, Copy, Debug)]
pub struct Shadow {
    pub foot: Rect,
    pub height: f32,
}

/// Each shadow covers its foot and the same foot moved to the right of the
/// screen, with all there is between them. Flat, in world units.
pub fn shadows(all: impl IntoIterator<Item = Shadow>) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for Shadow { foot, height } in all {
        let away = Vec2::new(0.62, -0.62) * height;
        let foot = foot.corners(0.0);
        // Convex: in turning order, the corners facing away move, the others stay, and
        // the two in between do both.
        let first = positions.len() as u32;
        for i in 0..4 {
            let normal = |a: Vec2, b: Vec2| -(b - a).perp();
            let (before, after) = (
                normal(foot[(i + 3) % 4], foot[i]).dot(away) > 0.0,
                normal(foot[i], foot[(i + 1) % 4]).dot(away) > 0.0,
            );
            let mut push = |p: Vec2| positions.push(to_world(p).extend(0.0).to_array());
            match (before, after) {
                (true, true) => push(foot[i] + away),
                (false, false) => push(foot[i]),
                (false, true) => {
                    push(foot[i]);
                    push(foot[i] + away);
                }
                (true, false) => {
                    push(foot[i] + away);
                    push(foot[i]);
                }
            }
        }
        for i in first + 1..positions.len() as u32 - 1 {
            indices.extend([first, i, i + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U32(indices))
}

/// What the walls and the roof of a house share.
struct Shape {
    /// The ridge goes along it.
    a: Vec2,
    /// From the ridge to the wall under the eave.
    half: f32,
    walls_height: f32,
    /// From the top of the walls to the ridge.
    rise: f32,
    tint: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::houses::samples::twelve_houses;

    fn folded(house: &House) -> Fold {
        let mut fold = Fold::default();
        fold.house(house);
        fold
    }

    #[test]
    fn a_house_is_a_few_triangles() {
        for (i, house) in twelve_houses().iter().enumerate() {
            let fold = folded(house);
            assert!((15..=60).contains(&fold.triangles()), "house {i}: {}", fold.triangles());
            assert!(fold.positions.iter().all(|p| p.is_finite()));
            assert_eq!(fold.positions.len(), fold.uvs.len());
            assert_eq!(fold.positions.len(), fold.colors.len());
        }
    }

    #[test]
    fn the_same_house_is_the_same_everywhere() {
        let house = twelve_houses()[1];
        assert_eq!(folded(&house).uvs, folded(&house).uvs);
        assert_ne!(folded(&house).uvs, folded(&House { seed: 99, ..house }).uvs);
    }

    /// Twice the area of a triangle, negative when it turns the other way.
    fn turn([a, b, c]: [Vec2; 3]) -> f32 {
        (b - a).perp_dot(c - a)
    }

    #[test]
    fn no_piece_is_mirrored() {
        // A mirrored piece turns one way in the atlas and the other way on the screen.
        for degrees in 0..360 {
            let angle = (degrees as f32).to_radians();
            for house in twelve_houses() {
                let fold = folded(&House { angle, sign: None, ..house });
                for t in fold.indices.chunks(3) {
                    let corners = [t[0] as usize, t[1] as usize, t[2] as usize];
                    let atlas = turn(corners.map(|i| Vec2::from(fold.uvs[i]) * 128.0));
                    let screen = turn(corners.map(|i| {
                        let p = fold.positions[i];
                        Vec2::new(p.x - p.y, (p.x + p.y) / 2.0 - p.z)
                    }));
                    assert!(atlas * screen > -1e-2, "{degrees} degrees: {atlas} {screen}");
                }
            }
        }
    }

    #[test]
    fn a_shadow_is_convex() {
        for degrees in 0..360 {
            let house = House { angle: (degrees as f32).to_radians(), ..twelve_houses()[0] };
            let mesh = shadows([house.shadow()]);
            let Some(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|p| p.as_float3()) else {
                panic!("no positions");
            };
            let points: Vec<Vec2> = positions.iter().map(|p| Vec3::from(*p).truncate()).collect();
            let n = points.len();
            assert_eq!(n, 6);
            let turns: Vec<f32> =
                (0..n).map(|i| turn([points[i], points[(i + 1) % n], points[(i + 2) % n]])).collect();
            assert!(turns.iter().all(|t| *t <= 1e-2), "{degrees} degrees: {turns:?}");
        }
    }

    #[test]
    fn every_material_and_shape_has_its_pieces() {
        use {Front::*, Ridge::*, Roof::*, Wall::*};
        let house = twelve_houses()[0];
        for wall in [Limestone, Sandstone, Basalt, Granite, Brick, Wood, HalfTimber] {
            for roof in [Tile, Slate, Thatch, Shingle] {
                for front in [Home, Shop, Workshop, Passage, Shed, Arcade] {
                    for ridge in [Along, Gable, Hipped] {
                        for (angle, floors, snow) in [(0.0, 1, false), (0.8, 2, true), (2.0, 5, false), (4.0, 3, true)] {
                            // Panics on a piece that is not in the atlas.
                            folded(&House { wall, roof, front, ridge, angle, floors, snow, dormers: 2, ..house });
                        }
                    }
                }
            }
        }
    }
}
