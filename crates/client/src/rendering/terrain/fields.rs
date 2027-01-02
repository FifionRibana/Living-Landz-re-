//! The fields for the shader of the ground, `fields.wgsl`: a small texture for each chunk, with
//! the cells of its neighbours that a point near the edge looks at.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat};
use shared::TerrainChunkId;
use shared::constants::{CHUNK_SIZE, HEX_RATIO, HEX_SIZE, METRES_PER_UNIT};
use shared::farming::{Climate, Crop, CropKind, Field, FieldState, Pattern, Plant};
use shared::grid::GridCell;

use super::components::Terrain;
use super::materials::TerrainMaterial;
use crate::state::resources::{GameDataCache, WorldCache};
use crate::ui::screens::facts::now;

/// How far a cell weighs, in metres on the ground. As in the shader, like the flags below.
pub const REACH: f64 = 62.163;
/// The width of a strip of a field.
const STRIP: f64 = 15.0;

const ROWS: u32 = 1;
const TUFTS: u32 = 2;
const STRIPS: u32 = 4;
const SHEAVES: u32 = 8;
const ORCHARD: u32 = 16;
const NEAR: u32 = 32;

type Rgb = [f32; 3];
const EARTH: Rgb = [127.0, 99.0, 80.0];
const SEEDED: Rgb = [154.0, 133.0, 103.0];
const GREEN: Rgb = [103.0, 137.0, 90.0];
const STRAW: Rgb = [179.0, 162.0, 121.0];
const GRASS: Rgb = [132.0, 151.0, 122.0];

/// In place of a crop, for a rest that follows none.
const NO_CROP: i16 = 255;

/// Between two columns, and between two cells of a column, in world units.
const STEP: DVec2 = DVec2::new(1.5 * HEX_SIZE as f64, 1.732_050_807_568_877_2 * (HEX_SIZE * HEX_RATIO.y) as f64);
/// How far a cell weighs, in world units: the ground is seen from above and turned.
const FAR: DVec2 = DVec2::new(REACH / METRES_PER_UNIT as f64 * 1.414_213_6, REACH / METRES_PER_UNIT as f64 * 0.707_106_8);

/// Same fields as in `fields.wgsl`.
#[derive(Clone, Copy, Default, PartialEq, Debug, ShaderType)]
pub struct FieldParams {
    first: Vec2,
    step: Vec2,
    odd: f32,
    metres_per_unit: f32,
    present: f32,
    _pad: f32,
}

/// What a cell shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Cells of the same number are of the same field.
    pub key: f32,
    color: Rgb,
    /// How much the rows show.
    contrast: f32,
    /// Between two rows, in metres.
    spacing: f32,
    flags: u32,
    angle: i16,
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn rgb(hex: &str) -> Rgb {
    let color = Srgba::hex(hex).unwrap_or(Srgba::WHITE);
    [color.red, color.green, color.blue].map(|v| v * 255.0)
}

/// The colour of a crop that has grown so much, and how much its rows show.
fn growing(crop: &Crop, growth: f32) -> (Rgb, f32) {
    let green = GREEN.map(|v| v * (0.92 + 0.016 * f32::from(crop.id * 37 % 10)));
    let mut steps = vec![
        (0.0, EARTH, 0.16),
        (0.03, SEEDED, 0.10),
        (0.14, mix(SEEDED, green, 0.5), 0.12),
        (0.36, green, 0.10),
        (0.58, green.map(|v| v * 0.96), 0.09),
    ];
    if let Some(flower) = crop.params.flower.as_deref().map(rgb) {
        steps.extend([(0.66, flower, 0.07), (0.8, flower, 0.07)]);
    }
    steps.push((1.0, rgb(&crop.params.ripe), 0.08));
    let next = steps.iter().position(|step| growth <= step.0).unwrap_or(steps.len() - 1).max(1);
    let ((from, a, r), (to, b, q)) = (steps[next - 1], steps[next]);
    let t = ((growth - from) / (to - from)).clamp(0.0, 1.0);
    (mix(a, b, t), r + (q - r) * t)
}

/// What is left of a crop.
fn stubble(crop: &Crop) -> Rgb {
    if crop.kind == CropKind::Cereal { STRAW } else { mix(EARTH, GRASS, 0.4) }
}

/// How a field looks. `plant` finds a plant by its number.
pub fn look<'a>(field: &Field, plant: impl Fn(i16) -> Option<Plant<'a>>) -> Look {
    let growth = field.growth as f32;
    let resting = field.crop.is_none();
    let now = field.crop.and_then(&plant);
    // A field already cut still shows what grew there, beside what is still standing.
    let before = match field.rotation.last() {
        Some(&last) if resting || field.state == FieldState::Cut => plant(last),
        Some(_) => None,
        None => now.filter(|_| field.state == FieldState::Cut),
    };
    let grass = |id: i16, flags| Look {
        key: f32::from(id) * 256.0 + f32::from(field.row_angle),
        color: GRASS,
        contrast: 0.0,
        spacing: 1.1,
        flags,
        angle: field.row_angle,
    };
    let of = |crop: &Crop, color, contrast| {
        let (spacing, flags) = match crop.params.pattern {
            Pattern::Full => (crop.params.row_m.max(1.1), STRIPS),
            Pattern::Rows | Pattern::Tufts => (crop.params.row_m, 0),
        };
        Look { color, contrast, spacing, ..grass(crop.id, flags) }
    };
    if let Some(Plant::Crop(crop)) = before {
        // The grass comes back as the field rests.
        let rested = if resting { growth } else { 0.0 };
        let mut cut = of(crop, mix(stubble(crop), GRASS, rested), 0.10 * (1.0 - rested));
        if crop.kind == CropKind::Cereal && rested < 0.3 {
            cut.flags |= SHEAVES;
        }
        return cut;
    }
    match now {
        None => grass(NO_CROP, STRIPS),
        Some(Plant::Orchard(orchard)) => {
            Look { color: GRASS.map(|v| v * 0.93), ..grass(orchard.id, ORCHARD) }
        }
        Some(Plant::Crop(crop)) => match field.state {
            FieldState::Marked => of(crop, mix(GRASS, EARTH, 0.35), 0.0),
            FieldState::Cut => of(crop, GRASS, 0.0),
            FieldState::Frozen => of(crop, mix(EARTH, STRAW, 0.5), 0.10),
            FieldState::Ploughed | FieldState::Sown => {
                let (color, contrast) = growing(crop, growth);
                let mut look = of(crop, color, contrast);
                if growth > 0.12 {
                    look.flags |= match crop.params.pattern {
                        Pattern::Full => 0,
                        Pattern::Rows => ROWS,
                        Pattern::Tufts => ROWS | TUFTS,
                    };
                }
                look
            }
        },
    }
}

/// Where the rows are at the centre of a cell, counted from the origin of the world. In double
/// precision: the far end of a map is 300 km away, and a row may be 90 cm wide.
fn starts(center: DVec2, look: &Look) -> [f32; 4] {
    let ground = DVec2::new(center.x - 2.0 * center.y, -center.x - 2.0 * center.y) * 0.5 * f64::from(METRES_PER_UNIT);
    let along = DVec2::from_angle(f64::from(look.angle).to_radians());
    let (s, t) = (along.perp().dot(ground), along.dot(ground));
    let row = s / f64::from(look.spacing);
    let line = s / 6.0;
    let (across_row, along_row) = if look.flags & SHEAVES != 0 {
        ((t / 7.5 + line.floor() * 0.37).rem_euclid(1.0), line.rem_euclid(1.0))
    } else {
        let tufts = t / (f64::from(look.spacing) * 0.8) * TAU + row.floor() * 2.1;
        (tufts.rem_euclid(TAU), 0.0)
    };
    [(s / STRIP).rem_euclid(1024.0), row.rem_euclid(1.0), across_row, along_row].map(|v| v as f32)
}

/// The texture of a chunk: its size in cells, then its values.
#[derive(Clone, PartialEq, Debug)]
pub struct FieldMap {
    pub params: FieldParams,
    size: UVec2,
    values: Vec<f32>,
}

impl FieldMap {
    /// Nothing without a field in the chunk or close enough to spread over it.
    pub fn new(chunk: TerrainChunkId, looks: &HashMap<GridCell, Look>) -> Option<Self> {
        let corner = DVec2::new(chunk.x.into(), chunk.y.into()) * CHUNK_SIZE.as_dvec2();
        let first_column = ((corner.x - FAR.x) / STEP.x).ceil() as i32;
        let columns = ((corner.x + f64::from(CHUNK_SIZE.x) + FAR.x) / STEP.x).floor() as i32 - first_column + 1;
        // Of the even columns; the odd ones are half a cell further.
        let first_row = ((corner.y - FAR.y) / STEP.y).floor() as i32;
        let rows = ((corner.y + f64::from(CHUNK_SIZE.y) + FAR.y) / STEP.y).ceil() as i32 - first_row + 1;

        // `hexx` counts the rows down a column by its own cells: r + q / 2.
        let cell = |column: i32, row: i32| GridCell { q: column, r: row - column.div_euclid(2) };
        let is_near = |column: i32, row: i32| {
            (-2..=2).any(|c| (-2..=2).any(|r| looks.contains_key(&cell(column + c, row + r))))
        };
        let size = UVec2::new(columns as u32, rows as u32);
        let mut values = Vec::with_capacity((columns * rows) as usize * 8);
        for row in first_row..first_row + rows {
            for column in first_column..first_column + columns {
                let near = if is_near(column, row) { NEAR } else { 0 };
                let Some(look) = looks.get(&cell(column, row)) else {
                    values.extend([0.0, 0.0, 0.0, (near << 12) as f32, 0.0, 0.0, 0.0, 0.0]);
                    continue;
                };
                let half = f64::from(column.rem_euclid(2)) * 0.5;
                let center = DVec2::new(column.into(), f64::from(row) + half) * STEP;
                let color = look.color.iter().fold(0, |all, v| all << 8 | v.round().clamp(0.0, 255.0) as u32);
                let packed = (look.spacing * 1000.0).round() as u32 | (look.flags | near) << 12;
                values.extend([look.key, color as f32, look.contrast, packed as f32]);
                values.extend(starts(center, look));
            }
        }
        let params = FieldParams {
            first: (DVec2::new(first_column.into(), first_row.into()) * STEP - corner).as_vec2(),
            step: STEP.as_vec2(),
            odd: first_column.rem_euclid(2) as f32,
            metres_per_unit: METRES_PER_UNIT,
            present: 1.0,
            _pad: 0.0,
        };
        let seen = values.chunks(8).any(|cell| cell[0] != 0.0);
        seen.then_some(Self { params, size, values })
    }

    pub fn image(&self) -> Image {
        Image::new(
            Extent3d { width: self.size.x * 2, height: self.size.y, depth_or_array_layers: 1 },
            TextureDimension::D2,
            self.values.iter().flat_map(|v| v.to_le_bytes()).collect(),
            TextureFormat::Rgba32Float,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

/// Seconds between two looks at how much the fields have grown.
pub const GROWING: f32 = 5.0;

/// The fields as they are now.
pub fn grown(world: &WorldCache, game: &GameDataCache) -> impl Iterator<Item = Field> {
    let speed = game.speed_factor.max(1) as f64;
    world.fields().map(move |field| {
        let mut field = field.clone();
        let plant = field.crop.and_then(|id| game.farming.plant(id));
        let climate = Climate::now(world.mean(&field.chunk).unwrap_or_default(), speed);
        field.pass(plant, &climate, ((now() as f64 - field.computed_at) / 86_400.0).max(0.0));
        field
    })
}

/// Paints the fields again when one changed, when a chunk appears, and as they grow. A chunk
/// that would not change is left alone.
pub fn paint_fields(
    time: Res<Time>,
    game: Res<GameDataCache>,
    world: Res<WorldCache>,
    chunks: Query<(Ref<Terrain>, &MeshMaterial2d<TerrainMaterial>)>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut painted: Local<HashMap<AssetId<TerrainMaterial>, FieldMap>>,
    mut next: Local<f32>,
    mut seen: Local<u64>,
) {
    let all = *seen != world.fields_version() || time.elapsed_secs() >= *next;
    if !all && !chunks.iter().any(|(chunk, _)| chunk.is_added()) {
        return;
    }
    if all {
        *next = time.elapsed_secs() + GROWING;
        *seen = world.fields_version();
    }
    let looks: HashMap<GridCell, Look> =
        grown(&world, &game).map(|field| (field.cell, look(&field, |id| game.farming.plant(id)))).collect();
    let mut alive = HashSet::new();
    for (chunk, material) in &chunks {
        alive.insert(material.id());
        if !all && !chunk.is_added() {
            continue;
        }
        let id = material.id();
        let map = FieldMap::new(chunk.id, &looks);
        if painted.get(&id) == map.as_ref() {
            continue;
        }
        let Some(material) = materials.get_mut(id) else { continue };
        material.show_fields(map.as_ref(), &mut images);
        match map {
            Some(map) => painted.insert(id, map),
            None => painted.remove(&id),
        };
    }
    painted.retain(|id, _| alive.contains(id));
}

#[cfg(test)]
mod tests {
    use hexx::HexLayout;

    use super::*;

    fn wheat() -> Crop {
        serde_json::from_value(serde_json::json!({
            "id": 1, "slug": "wheat", "kind": "cereal", "item": 1,
            "params": {
                "temp_min": 4.0, "temp_best": 14.0, "frost_kills_below": -12.0, "water": "any", "yield": 180.0,
                "soil_cost": 12.0, "work_h": 10.0, "ripe": "#c0a66b", "flower": null, "row_m": 0.9,
                "pattern": "plein", "height_m": 0.9
            }
        }))
        .unwrap()
    }

    fn field(q: i32, r: i32) -> Field {
        Field {
            cell: GridCell { q, r },
            chunk: TerrainChunkId { x: 0, y: 0 },
            crop: Some(1),
            farm: None,
            row_angle: 54,
            state: FieldState::Sown,
            growth: 1.0,
            care: 0.0,
            fertility: 70.0,
            waiting_days: 0.0,
            age_days: 0.0,
            eaten: 0.0,
            fenced: false,
            rotation: vec![],
            computed_at: 0.0,
        }
    }

    fn shown(field: &Field, crop: &Crop) -> Look {
        look(field, |id| (id == 1).then_some(Plant::Crop(crop)))
    }

    #[test]
    fn a_crop_has_the_colours_of_the_reference() {
        // teinte("wheat" or "flax", ...) in docs/champs/reference/champs.py
        let wheat = wheat();
        let mut flax = Crop { id: 9, ..wheat.clone() };
        (flax.params.ripe, flax.params.flower) = ("#c0b083".into(), Some("#7f9dbd".into()));
        for (crop, growth, color, contrast) in [
            (&wheat, 0.0, [127, 99, 80], 0.16),
            (&wheat, 0.05, [150, 134, 102], 0.1036),
            (&wheat, 0.2, [124, 138, 97], 0.1145),
            (&wheat, 0.72, [132, 146, 95], 0.0867),
            (&wheat, 1.0, [192, 166, 107], 0.08),
            (&flax, 0.5, [97, 129, 85], 0.0936),
            (&flax, 0.72, [127, 157, 189], 0.07),
            (&flax, 0.9, [160, 166, 160], 0.075),
        ] {
            let (found, rows) = growing(crop, growth);
            let close = found.iter().zip(color).all(|(a, b): (_, i32)| (a - b as f32).abs() < 0.51);
            assert!(close, "{} {growth}: {found:?}", crop.slug);
            assert!((rows - contrast).abs() < 1e-4);
        }
    }

    #[test]
    fn a_cut_field_stays_beside_what_still_stands() {
        let wheat = wheat();
        let standing = Field { rotation: vec![0], ..field(0, 0) };
        let mut cut = standing.clone();
        cut.turn();
        let (standing, cut_look) = (shown(&standing, &wheat), shown(&cut, &wheat));
        assert_eq!((cut_look.key, cut_look.color), (standing.key, STRAW));
        assert!(cut_look.flags & SHEAVES != 0);
        // Rested, it is grass; then its next crop starts another field.
        cut.growth = 1.0;
        assert_eq!(shown(&cut, &wheat).color, GRASS);
        cut.turn();
        assert_eq!((cut.crop, shown(&cut, &wheat).color), (Some(1), GRASS));
    }

    #[test]
    fn the_cells_are_where_the_grid_puts_them() {
        let layout = HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE);
        let wheat = wheat();
        for chunk in [(0, 0), (3, 2), (-2, -5)].map(|(x, y)| TerrainChunkId { x, y }) {
            let corner = Vec2::new(chunk.x as f32, chunk.y as f32) * CHUNK_SIZE;
            for at in [Vec2::ZERO, Vec2::new(450.0, 300.0), CHUNK_SIZE] {
                let cell = GridCell::from_hex(&layout.world_pos_to_hex(corner + at));
                let looks = HashMap::from([(cell, shown(&field(cell.q, cell.r), &wheat))]);
                let map = FieldMap::new(chunk, &looks).unwrap();
                let i = map.values.chunks(8).position(|cell| cell[0] != 0.0).unwrap() as u32;
                let (column, row) = (i % map.size.x, i / map.size.x);
                // As in the shader.
                let half = ((column + map.params.odd as u32) % 2) as f32 * 0.5;
                let center = map.params.first + Vec2::new(column as f32, row as f32 + half) * map.params.step;
                assert!(center.distance(layout.hex_to_world_pos(cell.to_hex()) - corner) < 0.05);
                // Room for all the cells that a point of the edge looks at.
                assert!(map.params.first.cmple(Vec2::splat(-60.0)).any());
            }
        }
    }

    #[test]
    fn the_rows_go_on_from_one_cell_to_the_next() {
        let look = Look { angle: 33, ..shown(&field(0, 0), &wheat()) };
        // At the far end of a map.
        let one = DVec2::new(7222.0, 7222.0) * STEP;
        let step = DVec2::new(1.0, 0.5) * STEP;
        let ground = DVec2::new(step.x - 2.0 * step.y, -step.x - 2.0 * step.y) * 0.5 * f64::from(METRES_PER_UNIT);
        let s = DVec2::from_angle(33f64.to_radians()).perp().dot(ground);
        let (a, b) = (starts(one, &look), starts(one + step, &look));
        let row = f64::from(b[1]) - f64::from(a[1]) - s / f64::from(look.spacing);
        assert!((row - row.round()).abs() < 1e-3, "{row}");
        assert!((f64::from(b[0]) - f64::from(a[0]) - s / STRIP).abs() < 1e-3);
    }
}
