//! Fields, without a server, drawn by the shader of the ground.
//!
//! `cargo vitrine -- --fields` shows them; the wheel zooms, the left and right arrows go from
//! one landscape to the next.
//! `--images` saves them to `target/vitrine`, then quits.
//! `--bench` fills the window with fields, then with bare ground, and tells the time of a frame.
//! `--far` puts them at the end of a map of 400 km.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use bevy::window::PresentMode;
use shared::constants::{CHUNK_SIZE, METRES_PER_UNIT};
use shared::farming::{FARMING, Farming, Field, FieldState};
use shared::grid::GridCell;
use shared::{RoadChunkSdfData, StreetData, TerrainChunkId};

use super::fields::{FieldMap, look};
use super::materials::{ChunkInfo, RoadParams, TerrainMaterial};
use super::systems::create_road_sdf_texture;
use crate::rendering::houses::showcase::{self, CurrentImage, Images};
use crate::rendering::trees::{fields::Plot, showcase::{Country, seasons}};

/// World units per pixel at the scale of the captures 2 and 4.
const GROWTH_ZOOM: f32 = 1.0 / (4.4 * METRES_PER_UNIT);
const CELLS_ZOOM: f32 = 1.0 / (2.6 * METRES_PER_UNIT);
const ORCHARDS_ZOOM: f32 = 1.0 / (3.2 * METRES_PER_UNIT);

/// The name of an image starts with that of its landscape, and may end with a season.
const IMAGES: Images = Images(&[
    // Nothing yet: the shader of the ground takes a while to be ready.
    ("fields_warm_up_summer", CELLS_ZOOM),
    ("fields_warm_up_summer", CELLS_ZOOM),
    ("fields_growth", 1.2 * GROWTH_ZOOM),
    ("fields_cells", CELLS_ZOOM),
    ("fields_cut", CELLS_ZOOM),
    ("fields_apart", CELLS_ZOOM),
    ("fields_street", CELLS_ZOOM),
    ("fields_crops_0.5", 0.5),
    ("fields_crops_1", 1.0),
    ("fields_crops_4", 4.0),
    // Capture 5.
    ("fields_orchards_spring", ORCHARDS_ZOOM),
    ("fields_orchards_summer", ORCHARDS_ZOOM),
    ("fields_orchards_autumn", ORCHARDS_ZOOM),
    ("fields_orchards_winter", ORCHARDS_ZOOM),
]);

const LANDSCAPES: [&str; 7] = [
    "fields_growth",
    "fields_cells",
    "fields_cut",
    "fields_apart",
    "fields_street",
    "fields_orchards",
    // The last one, for the bench.
    "fields_crops",
];

/// Chunks between two landscapes, each of them around a corner where four chunks meet.
const APART: i32 = 8;

fn corner(landscape: usize) -> TerrainChunkId {
    let far = if showcase::asked("--far") { 430 } else { 0 };
    TerrainChunkId { x: far + landscape as i32 * APART, y: far }
}

fn middle(landscape: usize) -> Vec2 {
    let chunk = corner(landscape);
    Vec2::new(chunk.x as f32, chunk.y as f32) * CHUNK_SIZE
}

#[derive(Resource, Default)]
struct Shown(usize);

pub fn run() {
    let mut app = showcase::app("Living Landz : champs", IMAGES);
    app.add_plugins(Material2dPlugin::<TerrainMaterial>::default())
        .init_resource::<Shown>()
        .add_systems(Startup, (camera, landscapes))
        .add_systems(Update, choose);
    seasons(&mut app);
    if showcase::asked("--bench") {
        app.insert_resource(Shown(LANDSCAPES.len() - 1)).add_systems(Update, bench);
    }
    app.run();
}

fn camera(mut commands: Commands) {
    let scale = if showcase::asked("--bench") { 1.0 } else { CELLS_ZOOM };
    let view = OrthographicProjection { scale, ..OrthographicProjection::default_2d() };
    commands.spawn((Camera2d, Projection::Orthographic(view)));
}

fn choose(
    keys: Res<ButtonInput<KeyCode>>,
    image: Option<Res<CurrentImage>>,
    mut shown: ResMut<Shown>,
    mut camera: Single<&mut Transform, With<Camera2d>>,
) {
    let all = LANDSCAPES.len();
    let step = keys.just_pressed(KeyCode::ArrowRight) as usize + (all - 1) * keys.just_pressed(KeyCode::ArrowLeft) as usize;
    let of_image = image.and_then(|image| LANDSCAPES.iter().position(|name| image.0.starts_with(name)));
    shown.0 = of_image.unwrap_or((shown.0 + step) % all);
    camera.translation = middle(shown.0).extend(0.0);
}

/// A field of a crop, by its slug, on a cell counted from the middle of its landscape.
fn sample(farming: &Farming, slug: &str, column: i32, row: i32, angle: i16, growth: f64) -> Field {
    let crops = farming.crops.iter().map(|crop| (&crop.slug, crop.id));
    let mut plants = crops.chain(farming.orchards.iter().map(|orchard| (&orchard.slug, orchard.id)));
    let id = plants.find(|(known, _)| *known == slug).map(|(_, id)| id);
    Field {
        cell: GridCell { q: column, r: row - column.div_euclid(2) },
        chunk: TerrainChunkId { x: 0, y: 0 },
        crop: id,
        farm: None,
        row_angle: angle,
        state: FieldState::Sown,
        growth,
        care: 0.0,
        fertility: 70.0,
        waiting_days: 0.0,
        // For an orchard.
        age_days: growth * FARMING.orchard_full_days,
        eaten: 0.0,
        fenced: false,
        rotation: vec![],
        computed_at: 0.0,
    }
}

/// The landscapes, each around the cell (0, 0).
fn fields(farming: &Farming, landscape: &str) -> Vec<Field> {
    let block = |columns: std::ops::RangeInclusive<i32>, rows: std::ops::RangeInclusive<i32>| {
        columns.flat_map(move |column| rows.clone().map(move |row| (column, row)))
    };
    match landscape {
        // Capture 2: ploughed, sown, sprouting, green, ripe and cut. From left to right, then below.
        "fields_growth" => [0.0, 0.05, 0.2, 0.5, 1.0, 1.0]
            .into_iter()
            .enumerate()
            .flat_map(|(i, growth)| {
                let (x, y) = ((i as i32 % 3 - 1) * 4, 1 - (i as i32 / 3) * 4);
                block(x - 2..=x + 1, y - 2..=y + 1).map(move |(column, row)| {
                    let state = if i == 5 { FieldState::Cut } else { FieldState::Sown };
                    // One angle for each, or they would be a single field.
                    Field { state, ..sample(farming, "wheat", column, row, 91 + i as i16, growth) }
                })
            })
            .collect(),
        // Capture 3: every crop, in flower when it has one.
        "fields_crops" => farming
            .crops
            .iter()
            .enumerate()
            .flat_map(|(i, crop)| {
                let (x, y) = ((i as i32 % 6 - 3) * 4 + 1, 5 - (i as i32 / 6) * 4);
                let growth = if crop.params.flower.is_some() { 0.72 } else { 1.0 };
                block(x..=x + 3, y..=y + 3)
                    .map(move |(column, row)| sample(farming, &crop.slug, column, row, (i * 37 % 180) as i16, growth))
            })
            .collect(),
        // Capture 5: apple trees on the left, olive trees on the right; the last ones are young.
        "fields_orchards" => block(-6..=6, -4..=4)
            .map(|(column, row)| {
                let (slug, angle) = if column <= 0 { ("apple", 160) } else { ("olive", 20) };
                sample(farming, slug, column, row, angle, [1.0, 0.7, 0.2][(1 - row).clamp(0, 4) as usize / 2])
            })
            .collect(),
        // Capture 4: three cells are left to the grass, wheat on the left, flax on the right.
        _ => block(-3..=3, -2..=2)
            .filter_map(|(column, row)| {
                // The reference counts its rows by halves, downwards.
                let down = -(2 * row + column.rem_euclid(2));
                if down.abs() > 4 || [(-3, -1), (-2, 2), (0, 2)].contains(&(column, down)) {
                    return None;
                }
                let is_wheat = column < 0 || (column == 0 && down < 0);
                let (slug, angle, growth) = if is_wheat { ("wheat", 54, 1.0) } else { ("flax", 91, 0.72) };
                let mut field = sample(farming, slug, column, row, angle, growth);
                match landscape {
                    "fields_cut" if is_wheat && down < -1 => field.state = FieldState::Cut,
                    "fields_apart" => field.growth = if is_wheat && column >= -1 { 0.4 } else { 1.0 },
                    _ => {}
                }
                Some(field)
            })
            .collect(),
    }
}

/// The street of [`street`], for the trees.
fn traced(middle: Vec2) -> StreetData {
    let bend = (0..=12).map(|i| Vec2::new(0.0, 60.0) + 100.0 * Vec2::from_angle((i as f32 * 7.5 - 90.0).to_radians()));
    let points = [Vec2::new(-900.0, -40.0)].into_iter().chain(bend).map(|p| (middle + p).into()).collect();
    StreetData { cells: [GridCell { q: 0, r: 0 }; 2], points, width: 11.0, paved: false }
}

/// Distances to a street that crosses the landscape, as the server sends them.
fn street(chunk: TerrainChunkId, middle: Vec2) -> RoadChunkSdfData {
    const POINTS: UVec2 = UVec2::new(300, 252);
    let mut sdf = RoadChunkSdfData::new(POINTS.x as u16, POINTS.y as u16);
    let origin = Vec2::new(chunk.x as f32, chunk.y as f32) * CHUNK_SIZE;
    for y in 0..POINTS.y {
        for x in 0..POINTS.x {
            let at = origin + (Vec2::new(x as f32, y as f32) + 0.5) / POINTS.as_vec2() * CHUNK_SIZE - middle;
            // A bend: along the screen, then upwards.
            let distance = if at.x < 0.0 { (at.y + 40.0).abs() } else { at.distance(Vec2::new(0.0, 60.0)) - 100.0 };
            let edge = (distance.abs() - 5.5) / 50.0;
            let value = ((edge.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16;
            let i = ((y * POINTS.x + x) * 4) as usize;
            sdf.data[i..i + 2].copy_from_slice(&value.to_le_bytes());
        }
    }
    sdf
}

fn landscapes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let game = crate::ui::sample::game();
    let ground = meshes.add(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[x, y]| [x * CHUNK_SIZE.x, y * CHUNK_SIZE.y, 0.0]).to_vec(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3])),
    );
    let orchards = game.farming.orchards.iter();
    let slugs = orchards.map(|orchard| (orchard.params.tree_type_id, orchard.slug.clone())).collect();
    let mut country = Country { plots: HashMap::new(), streets: vec![], slugs };
    for (i, name) in LANDSCAPES.into_iter().enumerate() {
        // The cell nearest to the middle.
        let layout = hexx::HexLayout::flat().with_scale(shared::constants::HEX_RATIO * shared::constants::HEX_SIZE);
        let around = layout.world_pos_to_hex(middle(i));
        // An even column, for the odd ones to stay odd.
        let around = around - hexx::Hex::new(around.x.rem_euclid(2), 0);
        let mut looks = HashMap::new();
        for field in fields(&game.farming, name) {
            let cell = GridCell::from_hex(&(field.cell.to_hex() + around));
            looks.insert(cell, look(&field, |id| game.farming.plant(id)));
            country.plots.insert(cell, Plot::new(&field, &game.farming));
        }
        if name == "fields_street" {
            country.streets.push(traced(middle(i)));
        }
        let TerrainChunkId { x, y } = corner(i);
        for chunk in [(-1, -1), (0, -1), (-1, 0), (0, 0)].map(|(dx, dy)| TerrainChunkId { x: x + dx, y: y + dy }) {
            let origin = Vec2::new(chunk.x as f32, chunk.y as f32) * CHUNK_SIZE;
            let mut material = TerrainMaterial {
                chunk_info: ChunkInfo { world_offset_x: origin.x, world_offset_y: origin.y, ..default() },
                ..default()
            };
            if name == "fields_street" {
                material.road_sdf_texture = create_road_sdf_texture(&street(chunk, middle(i)), &mut images);
                material.road_params = RoadParams { has_roads: 1.0, ..material.road_params };
            }
            material.show_fields(FieldMap::new(chunk, &looks).as_ref(), &mut images);
            commands.spawn((
                Mesh2d(ground.clone()),
                MeshMaterial2d(materials.add(material)),
                Transform::from_translation(origin.extend(-1000.0)),
            ));
        }
    }
    commands.insert_resource(country);
}

/// Half the time with the fields, half without: the difference is what they cost.
fn bench(
    time: Res<Time<Real>>,
    mut window: Single<&mut Window>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    mut exit: MessageWriter<AppExit>,
    mut frames: Local<Vec<f32>>,
    mut with_fields: Local<Option<f32>>,
) {
    /// The first ones are spent on the pipelines.
    const SKIPPED: usize = 30;
    const FRAMES: usize = 330;
    window.present_mode = PresentMode::AutoNoVsync;
    frames.push(time.delta_secs() * 1000.0);
    // A slow machine stops after ten seconds.
    if frames.len() < FRAMES && (frames.len() < 2 * SKIPPED || frames[SKIPPED..].iter().sum::<f32>() < 10_000.0) {
        return;
    }
    let measured = &frames[SKIPPED..];
    let mean = measured.iter().sum::<f32>() / measured.len() as f32;
    frames.clear();
    if let Some(fields) = *with_fields {
        info!("A frame: {fields:.2} ms full of fields, {mean:.2} ms of bare ground");
        exit.write(AppExit::Success);
    } else {
        *with_fields = Some(mean);
        materials.iter_mut().for_each(|(_, material)| material.show_fields(None, &mut Assets::default()));
    }
}
