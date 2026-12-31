//! The 47 buildings, small and large, then a forge at twelve angles, without a server.
//!
//! `cargo vitrine -- --buildings` shows them; the wheel zooms, the left and right arrows
//! change page.
//! `cargo vitrine -- --buildings --images` saves them to `target/vitrine`, then quits.

use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use shared::BuildingTypeEnum;
use shared::constants::METRES_PER_UNIT;
use shared::ground::to_world;
use shared::kit::{BUILDINGS, Roof, Wall};

use super::atlas::{self, HouseAtlas};
use super::fold::{Fold, shadows};
use super::material::{HouseMaterial, ShadowMaterial};
use super::pieces::{Laid, Land, Skin};
use super::showcase::{CurrentImage, Images, app, asked, save_images};

/// World units per pixel.
const ZOOM: f32 = 1.0 / (5.4 * METRES_PER_UNIT);
const COLUMNS: usize = 4;
const ROWS: usize = 4;
const CELL: Vec2 = Vec2::new(310.0 * ZOOM, 205.0 * ZOOM);

const IMAGES: Images = Images(&[
    ("buildings_1", ZOOM),
    ("buildings_2", ZOOM),
    ("buildings_3", ZOOM),
    ("buildings_4", ZOOM),
    ("buildings_5", ZOOM),
    ("buildings_6", ZOOM),
    ("buildings_7_forge", ZOOM),
]);

/// The page shown, from 0.
#[derive(Resource, Default)]
struct Page(usize);

/// One building on a page.
struct Shown {
    kind: BuildingTypeEnum,
    size: usize,
    degrees: f32,
    side: f32,
}

pub fn run() {
    let mut app = app("Living Landz : bâtiments", IMAGES);
    app.add_plugins((
        Material2dPlugin::<HouseMaterial>::default(),
        Material2dPlugin::<ShadowMaterial>::default(),
    ))
    .init_resource::<Page>()
    .add_systems(Startup, (atlas::load, camera))
    .add_systems(
        Update,
        (atlas::join, buildings.run_if(resource_added::<HouseAtlas>), turn_page),
    );
    if asked("--images") {
        app.add_systems(Update, save_images.run_if(resource_exists::<HouseAtlas>).before(turn_page));
    }
    app.run();
}

fn camera(mut commands: Commands) {
    let view = OrthographicProjection { scale: ZOOM, ..OrthographicProjection::default_2d() };
    commands.spawn((Camera2d, Projection::Orthographic(view)));
}

fn turn_page(
    keys: Res<ButtonInput<KeyCode>>,
    image: Option<Res<CurrentImage>>,
    mut page: ResMut<Page>,
    mut camera: Single<&mut Transform, With<Camera2d>>,
) {
    let pages = IMAGES.0.len();
    if keys.just_pressed(KeyCode::ArrowRight) {
        page.0 = (page.0 + 1) % pages;
    } else if keys.just_pressed(KeyCode::ArrowLeft) {
        page.0 = (page.0 + pages - 1) % pages;
    } else if let Some(at) = image.and_then(|image| IMAGES.0.iter().position(|(name, _)| *name == image.0)) {
        page.0 = at;
    }
    let shift = Vec2::new(COLUMNS as f32 - 1.0, 1.0 - ROWS as f32) / 2.0;
    camera.translation = (center(page.0 * COLUMNS * ROWS) + shift * CELL).extend(0.0);
}

/// The middle of a place in the grid.
fn center(place: usize) -> Vec2 {
    Vec2::new((place % COLUMNS) as f32, -((place / COLUMNS) as f32)) * CELL
}

fn shown() -> Vec<Shown> {
    let kinds = BuildingTypeEnum::iter().filter(|kind| BUILDINGS.contains_key(kind));
    // As in the captures of docs/batiments.
    let mut all: Vec<_> = kinds
        .flat_map(|kind| [1, 3].map(|size| Shown { kind, size, degrees: -55.0, side: -1.0 }))
        .collect();
    let forges = (0..12).map(|i| {
        let degrees = i as f32 * 30.0 + 5.0;
        let (sin, cos) = degrees.to_radians().sin_cos();
        Shown { kind: BuildingTypeEnum::Forge, size: 2, degrees, side: if cos < sin { 1.0 } else { -1.0 } }
    });
    all.resize_with((IMAGES.0.len() - 1) * COLUMNS * ROWS, || Shown {
        kind: BuildingTypeEnum::Palissade,
        size: 0,
        degrees: 0.0,
        side: 1.0,
    });
    all.extend(forges);
    all
}

fn buildings(
    mut commands: Commands,
    atlas: Res<HouseAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HouseMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
) {
    let skin = Skin {
        wall: Wall::HalfTimber,
        roof: Roof::Tile,
        // Grassland.
        ground: [5.0 / 15.0, 5.0 / 15.0, 0.0],
        seed: 3,
    };
    let house_material = materials.add(HouseMaterial::new(atlas.0.clone()));
    let shadow_material = shadow_materials.add(ShadowMaterial::default());
    // Flat colours: the map will paint its own.
    let earth = colors.add(Color::srgb_u8(186, 172, 148));
    let paving = colors.add(Color::srgb_u8(178, 176, 168));
    for (i, Shown { kind, size, degrees, side }) in shown().into_iter().enumerate() {
        if size == 0 {
            continue;
        }
        let land = Land { origin: Vec2::ZERO, angle: degrees.to_radians(), side };
        let mut fold = Fold::default();
        let Laid { shadows: cast, yards } = fold.building(kind, size, land, skin);
        let foot = center(i) - Vec2::Y * 0.2 * CELL.y - to_world(land.at(0.0, 6.0));
        commands.spawn((
            Mesh2d(meshes.add(fold.into_mesh())),
            MeshMaterial2d(house_material.clone()),
            Transform::from_translation(foot.extend(-200.0)),
        ));
        commands.spawn((
            Mesh2d(meshes.add(shadows(cast))),
            MeshMaterial2d(shadow_material.clone()),
            Transform::from_translation(foot.extend(-300.0)),
        ));
        for (ground, rect) in yards {
            commands.spawn((
                Mesh2d(meshes.add(ConvexPolygon::new(rect.corners(0.0).map(to_world)).expect("a rectangle"))),
                MeshMaterial2d(if ground == "terre" { earth.clone() } else { paving.clone() }),
                Transform::from_translation(foot.extend(-900.0)),
            ));
        }
        commands.spawn((
            Text2d::new(format!("{kind:?} {size}")),
            TextFont { font_size: 13.0, ..default() },
            TextColor(Color::BLACK),
            Transform::from_translation((center(i) + Vec2::Y * 0.45 * CELL.y).extend(1.0))
                .with_scale(Vec3::splat(ZOOM)),
        ));
    }
}
