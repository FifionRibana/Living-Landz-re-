//! Nine landscapes, without a server, as in docs/arbres/captures/1_neuf_paysages.png.
//!
//! `cargo vitrine -- --trees` shows them; the wheel zooms, the left and right arrows change
//! the season.
//! `cargo vitrine -- --trees --images` saves them to `target/vitrine`, then quits.

use std::collections::HashSet;

use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use shared::constants::{HEX_RATIO, HEX_SIZE, METRES_PER_UNIT};

use super::*;
use crate::rendering::houses::showcase::{self, CurrentImage, Images};

/// What `cargo vitrine -- --fields` plants: the fields of its landscapes and their streets.
#[derive(Resource)]
pub struct Country {
    pub plots: HashMap<GridCell, Plot>,
    pub streets: Vec<StreetData>,
    pub slugs: HashMap<i16, String>,
}

/// World units per pixel at the scale of the capture.
const ZOOM: f32 = 1.0 / (4.2 * METRES_PER_UNIT);
const PANEL: Vec2 = Vec2::new(420.0 * ZOOM, 300.0 * ZOOM);

/// The name of a season in that of an image shows it.
const IMAGES: Images = Images(&[
    ("trees_spring", ZOOM),
    ("trees_summer", ZOOM),
    ("trees_zoom_1", 1.0),
    ("trees_zoom_2", 2.0),
    ("trees_autumn", ZOOM),
    ("trees_winter", ZOOM),
]);

/// Biome, colour of its ground, species, density.
const LANDSCAPES: [(u8, [u8; 3], [&str; 3], f32); 9] = [
    (11, [124, 140, 112], ["spruce", "larch", "scotsPine"], 0.8),
    (9, [128, 150, 118], ["beech", "linden", "oak"], 1.0),
    (9, [128, 150, 118], ["fir", "spruce", "beech"], 1.0),
    (5, [140, 164, 126], ["hawthorn", "oak", "elm"], 0.16),
    (10, [118, 142, 120], ["alder", "poplar", "willow"], 0.45),
    (8, [156, 166, 128], ["olive", "stonePine", "corkOak"], 0.45),
    (4, [186, 176, 120], ["acacia", "ebony", "baobab"], 0.13),
    (7, [108, 132, 96], ["mahogany", "nutmeg", "rosewood"], 1.0),
    (7, [196, 190, 150], ["mangrove", "coconut", "mahogany"], 0.4),
];

pub fn run() {
    let mut app = showcase::app("Living Landz : arbres", IMAGES);
    seasons(&mut app);
    app.add_systems(Startup, camera).add_systems(Update, landscapes.run_if(resource_added::<TreeAtlas>));
    app.run();
}

/// Draws the trees of the season, and saves the images once they are ready.
pub fn seasons(app: &mut App) {
    app.add_plugins((
        Material2dPlugin::<TreeMaterial>::default(),
        Material2dPlugin::<ShadowMaterial>::default(),
    ))
    .insert_resource(TreeSeason(Season::today()))
    .add_systems(
        Update,
        (
            choose_season,
            atlas::load.run_if(resource_changed::<TreeSeason>),
            atlas::join.run_if(resource_exists::<Loading>),
            country.run_if(resource_added::<TreeAtlas>.and(resource_exists::<Country>)),
        )
            .chain(),
    );
    if showcase::asked("--images") {
        let ready = resource_exists::<TreeAtlas>.and(not(resource_exists::<Loading>));
        app.add_systems(Update, showcase::save_images.run_if(ready).before(choose_season));
    }
}

fn choose_season(
    keys: Res<ButtonInput<KeyCode>>,
    image: Option<Res<CurrentImage>>,
    mut season: ResMut<TreeSeason>,
) {
    let step = keys.just_pressed(KeyCode::ArrowRight) as usize + 3 * keys.just_pressed(KeyCode::ArrowLeft) as usize;
    let image = image.filter(|image| image.is_changed());
    let of_image = image.and_then(|image| Season::ALL.into_iter().find(|s| image.0.ends_with(atlas::file(*s))));
    let next = of_image.unwrap_or(Season::ALL[(season.0 as usize + step) % 4]);
    season.set_if_neq(TreeSeason(next));
}

fn camera(mut commands: Commands) {
    let view = OrthographicProjection { scale: ZOOM, ..OrthographicProjection::default_2d() };
    commands.spawn((Camera2d, Projection::Orthographic(view)));
}

fn landscapes(
    mut commands: Commands,
    atlas: Res<TreeAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
) {
    let layout = HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE);
    let panel = |i: usize| Vec2::new(i as f32 % 3.0 - 1.0, 1.0 - (i / 3) as f32) * PANEL;
    let mut trees = Vec::new();
    for (i, (biome, ground, species, density)) in LANDSCAPES.into_iter().enumerate() {
        let [r, g, b] = ground;
        commands.spawn((
            Sprite::from_color(Color::srgb_u8(r, g, b), PANEL),
            Transform::from_translation(panel(i).extend(-900.0)),
        ));
        let slugs = HashMap::from([(1, species[0]), (2, species[1]), (3, species[2])]);
        let forest = Forest { species: [1, 2, 3], density, age: 90 };
        let around = Rect::from_center_size(panel(i), PANEL);
        for cell in layout.world_pos_to_hex(around.center()).range(5) {
            let grown = standing(&layout, GridCell::from_hex(&cell), &forest, &slugs);
            trees.extend(grown.into_iter().filter(|tree| around.contains(tree.foot)).map(|tree| {
                Standing { ground: [biome as f32 / 15.0, biome as f32 / 15.0, 0.0], ..tree }
            }));
        }
    }
    spawn(&mut commands, &mut trees, &atlas, &mut meshes, &mut materials, &mut shadow_materials);
}

fn country(
    mut commands: Commands,
    country: Res<Country>,
    atlas: Res<TreeAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
) {
    let layout = HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE);
    let chunks = country.plots.keys().flat_map(|cell| cell.to_hex().range(1));
    let chunks: HashSet<_> = chunks.map(|cell| GridCell::from_hex(&cell).to_chunk_id(&layout)).collect();
    let slugs = country.slugs.iter().map(|(id, slug)| (*id, slug.as_str())).collect();
    let started = std::time::Instant::now();
    let grown = chunks.iter().flat_map(|chunk| cultivated(&layout, *chunk, &country.plots, &country.streets, &slugs));
    let mut trees: Vec<_> = grown.map(|tree| Standing { ground: [9.0 / 15.0, 9.0 / 15.0, 0.0], ..tree }).collect();
    let took = started.elapsed().as_secs_f32() * 1000.0;
    info!("{} trees and bushes on {} chunks in {took:.1} ms", trees.len(), chunks.len());
    spawn(&mut commands, &mut trees, &atlas, &mut meshes, &mut materials, &mut shadow_materials);
}

fn spawn(
    commands: &mut Commands,
    trees: &mut [Standing],
    atlas: &TreeAtlas,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<TreeMaterial>,
    shadow_materials: &mut Assets<ShadowMaterial>,
) {
    let (tree_mesh, shadow_mesh) = into_meshes(trees);
    commands.spawn((Mesh2d(meshes.add(tree_mesh)), MeshMaterial2d(materials.add(TreeMaterial::new(atlas.0.clone())))));
    commands.spawn((
        Mesh2d(meshes.add(shadow_mesh)),
        MeshMaterial2d(shadow_materials.add(ShadowMaterial::default())),
        Transform::from_xyz(0.0, 0.0, -300.0),
    ));
}
