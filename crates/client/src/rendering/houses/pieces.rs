//! Folds the pieces a building is made of, see docs/batiments/regles.md: a function for each
//! sort of piece, none for a building. Port of docs/batiments/reference/batiment.py, whose
//! numbers are in reference.json; the order of the faces matters.
//!
//! Same axes as in fold.rs.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use shared::constants::METRES_PER_UNIT;
use shared::ground::{chance, to_world};
use shared::Stage;
use shared::kit::{BUILDINGS, Cover, Matter, Piece, PieceKind, Rgb, Roof, Top, Wall};
use shared::land::{Land, Rect};

use super::atlas::{has, size, uv};
use super::fold::{Fold, House, Paint, SNOW, Shadow, along, light, scaled, seen, side, wall_light};

/// The bare pieces are painted almost white: this is the colour to divide by.
const NEUTRAL: Rgb = [0.86, 0.84, 0.80];
const WHITE: Rgb = [1.0; 3];
/// Behind the posts of a hall.
const DARK_GROUND: Rgb = [0.33, 0.28, 0.23];
const DARK_GABLE: Rgb = [0.40, 0.31, 0.23];
/// An edge whose roof has no colour of its own.
const PLAIN_EDGE: Rgb = [138.0 / 255.0, 122.0 / 255.0, 102.0 / 255.0];
/// How far the roof of a volume goes past its walls.
const EAVE: f32 = 0.4;
/// Sides of a round piece.
const SIDES: usize = 14;
/// Objects are drawn larger than life, or an anvil would vanish.
const LARGER: f32 = 1.25;
const POSTS: &str = "claire/ouvert";
const FENCE: &str = "claire/cloture";
const SAIL: &str = "claire/aile";
const MOUTH: &str = "bouche";
const PORTAL: &str = "portail";

/// What a building is made with.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub wall: Wall,
    pub roof: Roof,
    /// The biomes under it, see `biome_at`.
    pub ground: Rgb,
    pub seed: i64,
}

/// What the buildings have apart from the mesh of their pieces.
#[derive(Default)]
pub struct Laid {
    pub shadows: Vec<Shadow>,
    /// The yards: "terre" or "pave".
    pub yards: Vec<(&'static str, Rect)>,
    pub smokes: Vec<Smoke>,
    /// The sails of the mills at work.
    pub sails: Fold,
}

/// Smoke, in metres.
pub struct Smoke {
    /// Where it comes out.
    from: Vec3,
    /// A point on the ground in front of its building, which never hides it.
    front: Vec2,
}

/// Walls covered by one piece of the atlas, with a top.
struct Volume<'a> {
    x: f32,
    y: f32,
    z: f32,
    width: f32,
    depth: f32,
    height: f32,
    /// A `*` stands for the side of the light.
    cell: &'a str,
    tint: Rgb,
    roof: Option<Cover>,
    top: Top,
    slope: Option<f32>,
    portal: bool,
    mouth: bool,
}

/// The colour that gives this one on a bare piece.
fn bare(color: Rgb) -> Rgb {
    std::array::from_fn(|i| color[i] / NEUTRAL[i])
}

fn roof_cell(roof: Roof, snow: bool) -> String {
    format!("toit/{}/0{}", roof.piece(), if snow { "/neige" } else { "" })
}

/// The four sides of a volume, as steps along x and y.
const AROUND: [(f32, f32); 4] = [(0.0, -1.0), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0)];
const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

/// The four corners of a cut of a piece, from the bottom left.
fn cut(name: &str, from: Vec2, to: Vec2) -> [[f32; 2]; 4] {
    [uv(name, from.x, from.y), uv(name, to.x, from.y), uv(name, to.x, to.y), uv(name, from.x, to.y)]
}

/// Every piece of the file has its pictures in the atlas.
pub fn check() -> Result<(), String> {
    for (kind, building) in BUILDINGS.iter() {
        for (i, pieces) in building.sizes.iter().enumerate() {
            for (j, piece) in pieces.iter().enumerate() {
                let object = (piece.kind == PieceKind::Object).then(|| format!("objet/{}", piece.what));
                let sign = piece.sign.as_ref().map(|sign| format!("enseigne/{sign}"));
                for name in [object, sign, piece.cell.clone()].into_iter().flatten() {
                    if !has(&name) {
                        return Err(format!(
                            "{kind:?}, size {}, piece {}: no \"{name}\" in the atlas",
                            i + 1,
                            j + 1
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// The yards, flat: see yard.wgsl. The earth first, then the paving.
pub fn yards_mesh(mut yards: Vec<(&'static str, Rect)>) -> Mesh {
    /// The uneven edge goes past the yard.
    const EDGE: f32 = 1.2;
    yards.sort_by_key(|(what, _)| *what != "terre");
    let corners = |rect: &Rect| CORNERS.map(|(i, j)| Vec2::new(i, j) * (rect.half + EDGE));
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    for (what, rect) in &yards {
        positions.extend(rect.corners(EDGE).map(|p| to_world(p).extend(0.0).to_array()));
        uvs.extend(corners(rect).map(|p| p.to_array()));
        colors.extend([[rect.half.x, rect.half.y, (*what != "terre") as u8 as f32, 1.0]; 4]);
    }
    quads(positions, uvs, colors)
}

/// The smokes, see smoke.wgsl. Each has its place in time from its place on the map.
pub fn smokes_mesh(smokes: &[Smoke]) -> Mesh {
    // All that its puffs reach, in metres from where it comes out.
    let reach = [(-1.0, -1.0), (4.5, -1.0), (4.5, 6.5), (-1.0, 6.5)];
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    for Smoke { from, front } in smokes {
        let out = to_world(from.truncate()) + Vec2::Y * from.z / METRES_PER_UNIT;
        let foot = to_world(*front).y;
        for (right, up) in reach {
            let p = out + Vec2::new(right, up) / METRES_PER_UNIT;
            positions.push([p.x, p.y, foot - p.y]);
            uvs.push([right, up]);
        }
        colors.extend([[chance(&[from.x as i64, from.y as i64, 60]), 0.0, 0.0, 1.0]; 4]);
    }
    quads(positions, uvs, colors)
}

fn quads(positions: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, colors: Vec<[f32; 4]>) -> Mesh {
    let first = (0..positions.len() as u32).step_by(4);
    let indices = first.flat_map(|i| [0, 1, 2, 0, 2, 3].map(|k| i + k)).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

/// The house of the kit that a piece is.
fn house(piece: &'static Piece, rank: usize, land: &Land, skin: &Skin) -> House {
    let front = match piece.face {
        0 => land.turn(0.0, -1.0),
        1 => land.turn(1.0, 0.0),
        2 => land.turn(0.0, 1.0),
        _ => land.turn(-1.0, 0.0),
    };
    House {
        center: land.at(piece.x, piece.y),
        angle: (-front.x).atan2(front.y),
        width: piece.width,
        depth: piece.depth,
        floors: piece.floors,
        wall: piece.wall.unwrap_or(skin.wall),
        roof: match piece.roof {
            Some(Cover::Roof(roof)) => roof,
            _ => skin.roof,
        },
        front: piece.front,
        ridge: piece.ridge,
        street_side: 1.0,
        dormers: piece.dormers,
        sign: piece.sign.as_deref(),
        snow: false,
        ground: skin.ground,
        seed: skin.seed * 31 + rank as i64,
    }
}

impl Fold {
    /// A building, or what stands of it. `ground`: the biomes under it, see `biome_at`.
    pub fn building(&mut self, stages: &[Stage], land: Land, ground: Rgb, seed: i64, laid: &mut Laid) {
        let mut rank = 0;
        let (first_shadow, first_smoke) = (laid.shadows.len(), laid.smokes.len());
        for Stage { wall, roof, pieces, worked } in stages {
            let skin = Skin { wall: *wall, roof: *roof, ground, seed };
            for piece in *pieces {
                self.building_piece(piece, rank, &land, &skin, *worked, laid);
                rank += 1;
            }
        }
        self.stand_on(ground);
        laid.sails.stand_on(ground);
        let feet = laid.shadows[first_shadow..].iter().flat_map(|shadow| shadow.foot.corners(0.0));
        let front = feet.max_by(|a, b| a.element_sum().total_cmp(&b.element_sum()));
        for smoke in &mut laid.smokes[first_smoke..] {
            smoke.front = front.unwrap_or(smoke.front);
        }
    }

    fn building_piece(&mut self, piece: &'static Piece, rank: usize, land: &Land, skin: &Skin, worked: bool, laid: &mut Laid) {
        let Piece { x, y, z, width, depth, height, .. } = *piece;
        let wall = piece.wall.unwrap_or(skin.wall);
        let roof = piece.roof.unwrap_or(Cover::Roof(skin.roof));
        let (bare_cell, bare_color) = wall.bare();
        let cell = piece.cell.as_deref().unwrap_or(bare_cell);
        let tint = bare(piece.color.map_or(bare_color, Matter::color));
        let volume = Volume {
            x,
            y,
            z,
            width,
            depth,
            height,
            cell,
            tint,
            roof: Some(roof),
            top: Top::Flat,
            slope: None,
            portal: false,
            mouth: false,
        };
        // Width, depth and height of its shadow.
        let mut casts = (width, depth, z + height);
        match piece.kind {
            PieceKind::House => {
                let house = House { snow: self.snow, ..house(piece, rank, land, skin) };
                self.house(&house);
                let high = house.walls_height() + width.min(depth) * 0.35;
                casts = if piece.face % 2 == 0 { (width, depth, high) } else { (depth, width, high) };
            }
            PieceKind::Hall => self.volume(
                land,
                Volume { cell: POSTS, tint: WHITE, top: piece.top.unwrap_or(Top::Slopes), ..volume },
            ),
            PieceKind::Nave => self.volume(
                land,
                Volume {
                    cell: "nef",
                    top: piece.top.unwrap_or(Top::Gable),
                    portal: piece.portal != 0,
                    ..volume
                },
            ),
            PieceKind::Tower => {
                let top = piece.top.unwrap_or(Top::Hipped);
                // A real tower has windows.
                let windows = height > 5.0 && piece.cell.is_none() && piece.mouth == 0 && top != Top::Flat;
                let floor = format!("{}/etage/*", wall.piece());
                let cell = if windows { &floor } else { cell };
                self.volume(
                    land,
                    Volume {
                        cell,
                        tint: if windows || cell == POSTS { WHITE } else { tint },
                        top,
                        slope: piece.slope,
                        mouth: piece.mouth != 0,
                        ..volume
                    },
                );
            }
            PieceKind::Round => {
                self.round(land, piece, cell, tint, roof);
                casts = (piece.radius * 1.6, piece.radius * 1.6, z + height);
            }
            PieceKind::Stack => self.volume(
                land,
                Volume {
                    cell: piece.cell.as_deref().unwrap_or("nu/planche"),
                    tint: bare(piece.color.unwrap_or(Matter::PaleWood).color()),
                    roof: None,
                    ..volume
                },
            ),
            PieceKind::Basin => {
                const EDGE: f32 = 0.45;
                self.volume(land, Volume { cell: "nu/pierre", height: EDGE, z: 0.0, roof: None, ..volume });
                self.repaint_last("nu/eau");
                casts.2 = 0.4;
            }
            PieceKind::Object => {
                self.object(land, piece);
                let wide = size(&format!("objet/{}", piece.what)).0 * 0.45 * piece.scale;
                casts = (wide, wide, 1.0);
            }
            PieceKind::Fence => return self.fence(land, &piece.points),
            PieceKind::Sails => {
                let fold = if worked { &mut laid.sails } else { self };
                return fold.sails(land, piece, worked);
            },
            PieceKind::Ground => {
                laid.yards.push((&piece.what, land.rect(x, y, width, depth)));
                return;
            }
        }
        if let Some(up) = piece.smoke.filter(|_| worked) {
            let from = land.at(x, y);
            laid.smokes.push(Smoke { from: from.extend(up), front: from });
        }
        if z < 0.5 {
            laid.shadows.push(Shadow { foot: land.rect(x, y, casts.0, casts.1), height: casts.2 });
        }
    }

    /// A strip of wall whose middle is `foot`, covered by a piece as many times as needed.
    fn strip(&mut self, foot: Vec3, t: Vec2, length: f32, height: f32, cell: &str, tint: Rgb) {
        let (wide, high) = size(cell);
        let columns = (length / wide - 0.01).ceil().max(1.0);
        let rows = (height / high).round_ties_even().max(1.0);
        let mut width = wide.min(length / columns);
        // Cut between two bays.
        if wide == 17.5 {
            width = (width / 2.5).round_ties_even().max(1.0) * 2.5;
        }
        let uvs = cut(cell, Vec2::ZERO, Vec2::new(width.max(1.0), high.min(height / rows)));
        let at = |s: f32, z: f32| foot + (t * (s / columns - 0.5) * length).extend(z / rows * height);
        for i in 0..columns as usize {
            for j in 0..rows as usize {
                let (s, z) = (i as f32, j as f32);
                let points = [at(s, z), at(s + 1.0, z), at(s + 1.0, z + 1.0), at(s, z + 1.0)];
                self.face(&points, &uvs, &[tint; 4], Paint::Wall);
            }
        }
    }

    fn volume(&mut self, land: &Land, volume: Volume) {
        let Volume { x, y, z, width, depth, height, cell, tint, .. } = volume;
        let at = |i: f32, j: f32, up: f32, out: f32| {
            land.at(x + i * (width / 2.0 + out), y + j * (depth / 2.0 + out)).extend(up)
        };
        let open = cell == POSTS;
        if open {
            // The dark ground is seen, and the posts at the back.
            self.plain(&CORNERS.map(|(i, j)| at(i, j, z + 0.02, 0.0)), DARK_GROUND);
        }
        for (i, j) in AROUND {
            let n = land.turn(i, j);
            if !seen(n) && !open {
                continue;
            }
            let shade = if seen(n) { wall_light(n) } else { 0.62 };
            let length = if i == 0.0 { width } else { depth };
            let foot = at(i, j, z, 0.0);
            if height > 0.05 {
                self.strip(foot, along(n), length, height, &cell.replace('*', side(n)), scaled(tint, shade));
            }
            // On the street.
            if j != -1.0 || !seen(n) {
                continue;
            }
            for (name, _) in [(PORTAL, volume.portal), (MOUTH, volume.mouth)].iter().filter(|(_, there)| *there) {
                let (wide, high) = size(name);
                let half = wide.min(length) / 2.0;
                let top = height.min(high * half * 2.0 / wide * 1.1);
                let foot = foot + (n * 0.03).extend(0.0);
                let t = along(n);
                let points = [(-half, 0.0), (half, 0.0), (half, top), (-half, top)]
                    .map(|(s, up)| foot + (t * s).extend(up));
                self.face(&points, &cut(name, Vec2::ZERO, Vec2::new(wide, high)), &[scaled(tint, shade); 4], Paint::Wall);
            }
        }
        self.top(land, &volume);
    }

    fn top(&mut self, land: &Land, volume: &Volume) {
        let Volume { x, y, width, depth, tint, roof, .. } = *volume;
        let high = volume.z + volume.height;
        let at = |i: f32, j: f32, up: f32, out: f32| {
            land.at(x + i * (width / 2.0 + out), y + j * (depth / 2.0 + out)).extend(up)
        };
        let kit = match roof {
            Some(Cover::Roof(roof)) => Some(roof),
            _ => None,
        };
        let sheet = Sheet {
            cell: kit.map_or("nu/plomb".into(), |roof| roof_cell(roof, self.snow)),
            tint: match roof {
                Some(Cover::Roof(_)) => WHITE,
                _ if self.snow => bare(SNOW),
                Some(Cover::Matter(matter)) => bare(matter.color()),
                None => tint,
            },
            edge: scaled(
                match roof {
                    Some(Cover::Roof(roof)) => roof.color(),
                    Some(Cover::Matter(matter)) => matter.color(),
                    None => PLAIN_EDGE,
                },
                0.6,
            ),
        };
        let slope = volume.slope.unwrap_or(kit.map_or(0.7, Roof::slope));
        match volume.top {
            Top::Slopes | Top::Gable => {
                let along_street = volume.top == Top::Slopes;
                let (length, half) = if along_street { (width, depth / 2.0) } else { (depth, width / 2.0) };
                let (long, rise) = (length / 2.0 + EAVE, half * slope);
                let run = half.hypot(rise) * (1.0 + EAVE / half);
                // `a` along the ridge, `d` away from it.
                let at = |a: f32, d: f32, up: f32| {
                    let (dx, dy) = if along_street { (a, d) } else { (d, a) };
                    land.at(x + dx, y + dy).extend(up)
                };
                let turn = |a: f32, d: f32| if along_street { land.turn(a, d) } else { land.turn(d, a) };
                let bottom = high - EAVE * slope;
                for s in [-1.0, 1.0] {
                    let out = s * (half + EAVE);
                    self.sheet(
                        &sheet,
                        &[at(-long, out, bottom), at(long, out, bottom), at(long, 0.0, high + rise), at(-long, 0.0, high + rise)],
                        &[(0.0, 0.0), (2.0 * long, 0.0), (2.0 * long, run), (0.0, run)],
                        turn(0.0, s),
                        1.0 / slope,
                    );
                }
                let gable = match roof {
                    Some(Cover::Matter(Matter::Canvas)) => scaled(bare(Matter::Canvas.color()), 0.6),
                    _ if volume.cell == POSTS => DARK_GABLE,
                    _ => scaled(tint, 0.84),
                };
                for s in [-1.0, 1.0] {
                    let n = turn(s, 0.0);
                    if seen(n) {
                        let end = s * (long - EAVE);
                        self.plain(
                            &[at(end, -half, high), at(end, half, high), at(end, 0.0, high + rise)],
                            scaled(gable, wall_light(n)),
                        );
                    }
                }
                if let Some(roof) = kit {
                    for s in [-0.25, 0.25] {
                        let (low, top) = (high + rise - 0.2, high + rise + 0.06);
                        self.plain(
                            &[at(-long, s, low), at(long, s, low), at(long, 0.0, top), at(-long, 0.0, top)],
                            if self.snow { SNOW } else { scaled(roof.color(), 0.8) },
                        );
                    }
                }
            }
            Top::Hipped => {
                let half = width.min(depth) / 2.0;
                let rise = half * volume.slope.unwrap_or(slope * 1.1);
                let bottom = high - EAVE * rise / half;
                let (ridge_x, ridge_y) = (((width - depth) / 2.0).max(0.0), ((depth - width) / 2.0).max(0.0));
                let ridge = |dx: f32, dy: f32| land.at(x + dx, y + dy).extend(high + rise);
                for (i, j) in AROUND {
                    let (mut points, eave, reach, level) = if i == 0.0 {
                        (
                            vec![at(-1.0, j, bottom, EAVE), at(1.0, j, bottom, EAVE), ridge(ridge_x, j * ridge_y)],
                            width,
                            depth / 2.0,
                            ridge_x,
                        )
                    } else {
                        (
                            vec![at(i, -1.0, bottom, EAVE), at(i, 1.0, bottom, EAVE), ridge(i * ridge_x, ridge_y)],
                            depth,
                            width / 2.0,
                            ridge_y,
                        )
                    };
                    let run = reach.hypot(rise) + EAVE;
                    let middle = eave / 2.0 + EAVE;
                    let mut cuts = vec![(0.0, 0.0), (2.0 * middle, 0.0), (middle + level, run)];
                    if level > 0.0 {
                        points.push(if i == 0.0 { ridge(-ridge_x, j * ridge_y) } else { ridge(i * ridge_x, -ridge_y) });
                        cuts.push((middle - level, run));
                    }
                    self.sheet(&sheet, &points, &cuts, land.turn(i, j), half / rise);
                }
            }
            Top::LeanTo => {
                let rise = depth * 0.5;
                let long = width + 2.0 * EAVE;
                self.sheet(
                    &sheet,
                    &[
                        at(-1.0, -1.0, high - 0.2, EAVE),
                        at(1.0, -1.0, high - 0.2, EAVE),
                        at(1.0, 1.0, high + rise, 0.0),
                        at(-1.0, 1.0, high + rise, 0.0),
                    ],
                    &[(0.0, 0.0), (long, 0.0), (long, depth * 1.12), (0.0, depth * 1.12)],
                    land.turn(0.0, -1.0),
                    2.0,
                );
            }
            _ => {
                let color = match roof {
                    _ if self.snow => bare(SNOW),
                    Some(Cover::Matter(matter)) => bare(matter.color()),
                    _ => scaled(tint, 1.06),
                };
                let cell = if volume.cell.starts_with("nu") { volume.cell } else { "nu/pierre" };
                let uvs = cut(cell, Vec2::ZERO, Vec2::new(width, depth).min(size(cell).into()));
                self.face(&CORNERS.map(|(i, j)| at(i, j, high, 0.0)), &uvs, &[color; 4], Paint::Wall);
                if volume.top == Top::Battlements {
                    for (i, j) in AROUND {
                        let length = if i == 0.0 { width } else { depth };
                        let count = (length / 1.6).round_ties_even().max(2.0);
                        let half = length / count * 0.3;
                        let shade = light(land.turn(i, j), 0.9, 0.15, 0.7).max(0.6);
                        for k in 0..count as usize {
                            let s = ((k as f32 + 0.5) / count - 0.5) * length;
                            let points = [(-half, 0.0), (half, 0.0), (half, 0.9), (-half, 0.9)].map(|(e, up)| {
                                let (dx, dy) = if i == 0.0 { (s + e, j * depth / 2.0) } else { (i * width / 2.0, s + e) };
                                land.at(x + dx, y + dy).extend(high + up)
                            });
                            self.plain(&points, scaled(tint, 0.84 * shade));
                        }
                    }
                }
            }
        }
    }

    /// One slope of a roof falling towards `n`, and its edge. `up` is how much it looks at
    /// the sky.
    fn sheet(&mut self, sheet: &Sheet, points: &[Vec3], cuts: &[(f32, f32)], n: Vec2, up: f32) {
        if n.x + n.y + up <= 0.02 {
            return;
        }
        let shade = light(n, 0.92, 0.14, 0.74);
        let (wide, high) = size(&sheet.cell);
        let longest = cuts.iter().fold(Vec2::ZERO, |max, (a, b)| max.max(Vec2::new(*a, *b)));
        // Shrink the cut when the slope is larger than the piece.
        let fit = ((wide - 0.2) / longest.x).min((high - 0.1) / longest.y).min(1.0);
        let uvs: Vec<_> = cuts.iter().map(|(a, b)| uv(&sheet.cell, 0.1 + a * fit, b * fit)).collect();
        let shades: Vec<_> = cuts
            .iter()
            .map(|(_, b)| scaled(sheet.tint, shade * if *b < 0.1 { 0.93 } else { 1.07 }))
            .collect();
        self.face(points, &uvs, &shades, Paint::Plain);
        let under = |p: Vec3| p - Vec3::Z * 0.22;
        self.plain(&[under(points[0]), under(points[1]), points[1], points[0]], scaled(sheet.edge, shade));
    }

    /// Oven, silo, well: wider at the bottom when it has a top radius.
    fn round(&mut self, land: &Land, piece: &Piece, cell: &str, tint: Rgb, roof: Cover) {
        let Piece { radius, height, z, .. } = *piece;
        let top_radius = piece.top_radius.unwrap_or(radius);
        let center = land.at(piece.x, piece.y);
        let around = |i: usize| Vec2::from_angle(TAU * i as f32 / SIDES as f32);
        let at = |i: usize, r: f32, up: f32| (center + around(i) * r).extend(up);
        let middle = |i: usize| (around(i) + around(i + 1)) / 2.0;

        let (wide, _) = size(cell);
        let rows = (height / 3.0).round_ties_even().max(1.0);
        let width = wide.min(TAU * radius / SIDES as f32);
        for i in 0..SIDES {
            let n = middle(i);
            if !seen(n) || height < 0.05 {
                continue;
            }
            let from = (i as f32 * width) % (wide - width).max(0.01);
            let uvs = cut(cell, Vec2::new(from, 0.0), Vec2::new(from + width, (height / rows).min(3.0)));
            for j in 0..rows as usize {
                let ring = |k: usize| {
                    let share = k as f32 / rows;
                    (radius + (top_radius - radius) * share, z + height * share)
                };
                let ((low_r, low), (high_r, high)) = (ring(j), ring(j + 1));
                let points = [at(i + 1, low_r, low), at(i, low_r, low), at(i, high_r, high), at(i + 1, high_r, high)];
                self.face(&points, &uvs, &[scaled(tint, wall_light(n)); 4], Paint::Wall);
            }
        }

        if piece.mouth != 0 {
            // On the street, or on the side when the street is behind.
            let mut n = land.turn(0.0, -1.0);
            if n.x + n.y <= 0.15 {
                let right = land.turn(1.0, 0.0);
                n = if right.x + right.y > 0.0 { right } else { -right };
            }
            let (half, up) = ((radius * 0.75).min(1.25), height.min(2.6));
            let out = radius * 0.97 + (top_radius - radius) * up / height * 0.6 + 0.05;
            let points = [(-half, 0.0, radius + 0.05), (half, 0.0, radius + 0.05), (half, up, out), (-half, up, out)]
                .map(|(s, up, out)| (center + n * out + along(n) * s).extend(up));
            self.face(&points, &cut(MOUTH, Vec2::ZERO, size(MOUTH).into()), &[scaled(tint, wall_light(n)); 4], Paint::Wall);
        }

        let high = z + height;
        let ring = |r: f32, up: f32| -> [Vec3; SIDES] { std::array::from_fn(|i| at(i, r, up)) };
        match piece.top.unwrap_or(Top::Cone) {
            Top::Hole => {
                self.plain(&ring(top_radius, high), [0.2, 0.17, 0.15]);
                self.plain(&ring(top_radius * 0.7, high + 0.02), [0.13, 0.1, 0.09]);
            }
            Top::Flat => self.plain(&ring(top_radius, high), if self.snow { SNOW } else { scaled(tint, 0.9) }),
            top => {
                let (eave, rise, steps): (f32, f32, &[f32]) = if top == Top::Dome {
                    (0.12, 0.85, &[0.0, 0.35, 0.7, 1.05, 1.57])
                } else {
                    (0.45, 1.15, &[0.0, FRAC_PI_2])
                };
                let reach = top_radius + eave;
                let rise = piece.top_height.unwrap_or(reach * rise);
                let (cell, tint, sheet) = match roof {
                    Cover::Roof(roof) => (roof_cell(roof, self.snow), WHITE, 18.0),
                    Cover::Matter(matter) => {
                        let cell = match matter {
                            Matter::Earth | Matter::Grass | Matter::Charcoal => "nu/terre",
                            Matter::Canvas => "nu/toile",
                            _ => "nu/plomb",
                        };
                        (cell.into(), bare(if self.snow { SNOW } else { matter.color() }), 8.0)
                    }
                };
                let width = TAU * reach / SIDES as f32;
                let tall = 0.98 * size(&cell).1.min(rise * 1.2);
                for step in steps.windows(2) {
                    let ((sin_a, a), (sin_b, b)) = (step[0].sin_cos(), step[1].sin_cos());
                    let up = (a - b) * reach / ((sin_b - sin_a) * rise);
                    let pointed = b <= 0.02;
                    for i in 0..SIDES {
                        let n = middle(i);
                        if n.x + n.y + up <= 0.02 {
                            continue;
                        }
                        let shade = (0.94 + 0.16 * (n.y - n.x)).clamp(0.62, 1.15);
                        let from = (i as f32 * width) % (sheet - width).max(0.01);
                        let (low, top) = (sin_a * tall, sin_b * tall);
                        let mut points = vec![at(i + 1, reach * a, high + rise * sin_a), at(i, reach * a, high + rise * sin_a)];
                        let mut uvs = vec![uv(&cell, from, low), uv(&cell, from + width, low)];
                        if pointed {
                            points.push(center.extend(high + rise * sin_b));
                            uvs.push(uv(&cell, from + width / 2.0, top));
                        } else {
                            points.extend([at(i, reach * b, high + rise * sin_b), at(i + 1, reach * b, high + rise * sin_b)]);
                            uvs.extend([uv(&cell, from + width, top), uv(&cell, from, top)]);
                        }
                        self.face(&points, &uvs, &vec![scaled(tint, shade); points.len()], Paint::Plain);
                    }
                }
            }
        }
    }

    /// A picture that faces the screen: it never turns.
    fn object(&mut self, land: &Land, piece: &Piece) {
        let name = format!("objet/{}", piece.what);
        let (wide, high) = size(&name);
        let scale = piece.scale * LARGER;
        let foot = land.at(piece.x, piece.y);
        let across = Vec2::new(-1.0, 1.0) * wide * scale / 4.0;
        let at = |s: f32, up: f32| (foot + across * s).extend(piece.z + up);
        let up = high * scale;
        let points = [at(1.0, 0.0), at(-1.0, 0.0), at(-1.0, up), at(1.0, up)];
        self.face(&points, &cut(&name, Vec2::ZERO, Vec2::new(wide, high)), &[WHITE; 4], Paint::Wall);
    }

    fn fence(&mut self, land: &Land, points: &[[f32; 2]]) {
        let (panel, high) = size(FENCE);
        let uvs = cut(FENCE, Vec2::ZERO, Vec2::new(panel, high));
        for ends in points.windows(2) {
            let (from, to) = (Vec2::from(ends[0]), Vec2::from(ends[1]));
            let count = (from.distance(to) / panel).round_ties_even().max(1.0);
            let at = |i: usize| {
                let p = from.lerp(to, i as f32 / count);
                land.at(p.x, p.y)
            };
            for i in 0..count as usize {
                let (mut a, mut b) = (at(i), at(i + 1));
                // From left to right on the screen.
                if a.x - a.y > b.x - b.y {
                    (a, b) = (b, a);
                }
                let points = [a.extend(0.0), b.extend(0.0), b.extend(high), a.extend(high)];
                self.face(&points, &uvs, &[[0.95; 3]; 4], Paint::Wall);
            }
        }
    }

    /// The four sails of a mill, in the plane of its front.
    fn sails(&mut self, land: &Land, piece: &Piece, turning: bool) {
        const AT_REST: f32 = 0.5;
        let street = land.turn(0.0, -1.0);
        let n = if street.x + street.y > 0.0 { street } else { -street };
        let hub = (land.at(piece.x, piece.y) + n * piece.radius).extend(piece.z);
        let (long, high) = size(SAIL);
        let uvs = cut(SAIL, Vec2::ZERO, Vec2::new(long, high));
        for i in 0..4 {
            let (sin, cos) = (AT_REST + i as f32 * FRAC_PI_2).sin_cos();
            let points = [(0.0, -0.7), (long, -0.7), (long, high - 0.7), (0.0, high - 0.7)]
                .map(|(q, e)| Vec2::new(q * cos - e * sin, q * sin + e * cos));
            if turning {
                self.turning_face(hub, along(n), &points, &uvs);
            } else {
                let points = points.map(|p| hub + (along(n) * p.x).extend(p.y));
                self.face(&points, &uvs, &[WHITE; 4], Paint::Wall);
            }
        }
    }
}

/// What the slopes of a roof share.
struct Sheet {
    cell: String,
    tint: Rgb,
    edge: Rgb,
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use shared::BuildingTypeEnum;
    use shared::kit::pieces;

    use super::*;

    /// A row of reference.json, written by the Python version: a building, how it stands,
    /// then its pieces but for the houses, whose windows are drawn at random.
    #[derive(Deserialize)]
    struct Row {
        id: i16,
        size: usize,
        angle: f32,
        side: f32,
        triangles: usize,
        /// Position, place in the atlas, colour: means over the vertices, each with its weight.
        means: [f32; 8],
        /// Centre and direction of the front of each house.
        houses: Vec<[f32; 4]>,
        /// Mean of the corners of the shadows, and how many there are.
        shadows: [f32; 3],
    }

    const GROUND: Rgb = [0.0; 3];

    fn rows() -> Vec<Row> {
        serde_json::from_str(include_str!("reference.json")).unwrap()
    }

    /// The feet of the shadows, then the same moved, as the reference does.
    fn shadow_mean(shadows: &[Shadow]) -> [f32; 3] {
        let mut sum = Vec2::ZERO;
        for shadow in shadows {
            let corners: Vec2 = shadow.foot.corners(0.0).into_iter().sum();
            sum += corners * 2.0 + Vec2::new(0.62, -0.62) * shadow.height * 4.0;
        }
        let mean = sum / (8 * shadows.len().max(1)) as f32;
        [mean.x, mean.y, shadows.len() as f32]
    }

    #[test]
    fn pieces_are_those_of_the_reference() {
        for row in rows() {
            let kind = BuildingTypeEnum::from_id(row.id).unwrap();
            let land = Land { origin: Vec2::new(3.0, -2.0), angle: row.angle, side: row.side };
            let skin = Skin { wall: Wall::HalfTimber, roof: Roof::Slate, ground: GROUND, seed: 3 };
            let (mut fold, mut unused) = (Fold::default(), Fold::default());
            let (mut laid, mut houses) = (Laid::default(), vec![]);
            for (i, piece) in pieces(kind, row.size).enumerate() {
                let is_house = piece.kind == PieceKind::House;
                if is_house {
                    let house = house(piece, i, &land, &skin);
                    let front = Vec2::from_angle(house.angle).perp();
                    houses.push([house.center.x, house.center.y, front.x, front.y]);
                }
                let fold = if is_house { &mut unused } else { &mut fold };
                fold.building_piece(piece, i, &land, &skin, false, &mut laid);
            }

            let what = format!("{kind:?}, size {}, {} rad", row.size, row.angle);
            assert_eq!(fold.triangles(), row.triangles, "{what}");
            let close = |a: &[f32], b: &[f32], slack: f32| {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < slack)
            };
            let means = fold.weighted_means();
            // The places in the atlas are in pixels.
            for (part, slack) in [(0..3, 2e-3), (3..5, 0.1), (5..8, 1e-3)] {
                let (ours, theirs) = (&means[part.clone()], &row.means[part]);
                assert!(close(ours, theirs, slack), "{what}: {ours:?}, not {theirs:?}");
            }
            assert!(close(houses.as_flattened(), row.houses.as_flattened(), 1e-3), "{what}");
            let shadows = shadow_mean(&laid.shadows);
            assert!(close(&shadows, &row.shadows, 2e-3), "{what}: {shadows:?}, not {:?}", row.shadows);
        }
    }

    #[test]
    fn fires_smoke_and_sails_turn_only_at_work() {
        let land = Land { origin: Vec2::ZERO, angle: 0.4, side: 1.0 };
        for (kind, building) in BUILDINGS.iter() {
            let pieces = &building.sizes[0];
            let mut laid = [Laid::default(), Laid::default()];
            let folds = [false, true].map(|worked| {
                let mut fold = Fold::default();
                let stage = Stage { wall: Wall::Sandstone, roof: Roof::Tile, pieces, worked };
                fold.building(&[stage], land, GROUND, 1, &mut laid[worked as usize]);
                fold.triangles()
            });
            let [still, busy] = laid;
            assert!(still.smokes.is_empty() && still.sails.is_empty(), "{kind:?}");
            assert_eq!(busy.smokes.len(), pieces.iter().filter(|p| p.smoke.is_some()).count(), "{kind:?}");
            let sails = pieces.iter().filter(|p| p.kind == PieceKind::Sails).count();
            assert_eq!((busy.sails.triangles(), folds[0] - folds[1]), (8 * sails, 8 * sails), "{kind:?}");
        }
    }

    #[test]
    fn snow_changes_only_the_roofs() {
        let land = Land { origin: Vec2::ZERO, angle: 0.4, side: 1.0 };
        for (kind, building) in BUILDINGS.iter() {
            // Without the houses, whose windows are drawn after the roof.
            let pieces = building.sizes.iter().flatten().filter(|p| p.kind != PieceKind::House);
            let pieces: Vec<_> = pieces.collect();
            let [bare, snowy] = [false, true].map(|snow| {
                let skin = Skin { wall: Wall::Sandstone, roof: Roof::Tile, ground: GROUND, seed: 3 };
                let mut fold = Fold::new(snow);
                for piece in &pieces {
                    fold.building_piece(piece, 0, &land, &skin, false, &mut Laid::default());
                }
                fold
            });
            assert_eq!(bare.weighted_means()[..3], snowy.weighted_means()[..3], "{kind:?}");
            let roofs = pieces.iter().any(|p| matches!(p.kind, PieceKind::Hall | PieceKind::Nave | PieceKind::Tower));
            assert!(!roofs || bare.weighted_means() != snowy.weighted_means(), "{kind:?}");
        }
    }

    #[test]
    fn every_piece_is_in_the_atlas() {
        check().unwrap();
    }

    #[test]
    fn a_building_is_a_few_triangles() {
        let (mut all, mut count) = (0, 0);
        for kind in BUILDINGS.keys() {
            for size in 1..=3 {
                for step in 0..24 {
                    let land = Land {
                        origin: Vec2::ZERO,
                        angle: step as f32 * TAU / 24.0 + 0.01,
                        side: if step % 2 == 0 { 1.0 } else { -1.0 },
                    };
                    let sizes = BUILDINGS[kind].sizes[..size].iter();
                    let stages: Vec<_> =
                        sizes.map(|pieces| Stage { wall: Wall::Sandstone, roof: Roof::Tile, pieces, worked: false }).collect();
                    let mut fold = Fold::default();
                    fold.building(&stages, land, GROUND, step, &mut Laid::default());
                    assert!(fold.triangles() <= 320, "{kind:?}: {}", fold.triangles());
                    all += fold.triangles();
                    count += 1;
                }
            }
        }
        // 85 in the reference.
        assert!((75..95).contains(&(all / count)), "{}", all / count);
    }

    #[test]
    fn battlements_and_lean_tos_have_their_faces() {
        // No building of the file has these two tops yet.
        let land = Land { origin: Vec2::ZERO, angle: 0.4, side: -1.0 };
        let volume = |top| Volume {
            x: 0.0,
            y: 3.0,
            z: 0.0,
            width: 8.0,
            depth: 4.0,
            height: 3.0,
            cell: "nu/pierre",
            tint: WHITE,
            roof: None,
            top,
            slope: None,
            portal: false,
            mouth: false,
        };
        let triangles = |top| {
            let mut fold = Fold::default();
            fold.volume(&land, volume(top));
            fold.triangles()
        };
        // Two walls and a flat top; then 5 + 5 + 2 + 2 merlons.
        assert_eq!(triangles(Top::Flat), 6);
        assert_eq!(triangles(Top::Battlements), 6 + 14 * 2);
        assert_eq!(triangles(Top::LeanTo), 4 + 4);
    }
}
