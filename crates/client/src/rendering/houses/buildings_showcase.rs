//! The 47 buildings, small and large, then a forge at twelve angles, then as it is built and
//! grows, then those that smoke or turn at work, then some under the snow, without a
//! server.
//!
//! `cargo vitrine -- --buildings` shows them; the wheel zooms, the left and right arrows
//! change page.
//! `cargo vitrine -- --buildings --images` saves them to `target/vitrine`, then quits.

use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use shared::constants::METRES_PER_UNIT;
use shared::ground::to_world;
use shared::grid::GridCell;
use shared::kit::{BUILDINGS, PieceKind, Roof, Wall};
use shared::land::{Land, Place};
use shared::{BuildingBaseData, BuildingData, BuildingTypeEnum, Stage, TerrainChunkId, Tier};

use super::atlas::{self, HouseAtlas};
use super::fold::{Fold, shadows};
use super::material::{HouseMaterial, ShadowMaterial, SmokeMaterial, YardMaterial};
use super::pieces::{Laid, smokes_mesh, yards_mesh};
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
    ("buildings_8_chantier", ZOOM),
    ("buildings_9_travail", ZOOM),
    ("buildings_10_neige", ZOOM),
    ("buildings_11_neige", ZOOM),
    ("buildings_12_neige", ZOOM),
]);

/// The page shown, from 0.
#[derive(Resource, Default)]
struct Page(usize);

/// One building on a page.
struct Shown {
    name: String,
    stages: Vec<Stage>,
    degrees: f32,
    side: f32,
    snow: bool,
}

/// A building of size 1 to 3, the last one maybe under way; 0 for its main body alone.
fn building(kind: BuildingTypeEnum, size: usize, percent: u64) -> BuildingData {
    let place = Place { x: 0.0, y: 0.0, angle: 0.0, side: 1, largest: if size == 0 { 0 } else { 3 } };
    // All of them in half-timber, as in the captures.
    let tier = |site| Some(Tier { wall: Wall::HalfTimber, roof: Roof::Tile, site });
    let mut tiers = [None; 3];
    tiers[..size.max(1)].fill(tier(None));
    if percent < 100 {
        tiers[size.max(1) - 1] = tier(Some([0, 100]));
    }
    let base_data = BuildingBaseData {
        id: 0,
        category: kind.category(),
        building_type_id: kind.to_id(),
        chunk: TerrainChunkId { x: 0, y: 0 },
        cell: GridCell { q: 0, r: 0 },
        place: Some(place),
        tiers,
        worked: false,
        created_at: 0,
        quality: 50.0,
        durability: 1.0,
        damage: 0.0,
    };
    BuildingData { base_data }
}

pub fn run() {
    let mut app = app("Living Landz : bâtiments", IMAGES);
    app.add_plugins((
        Material2dPlugin::<HouseMaterial>::default(),
        Material2dPlugin::<ShadowMaterial>::default(),
        Material2dPlugin::<YardMaterial>::default(),
        Material2dPlugin::<SmokeMaterial>::default(),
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
    let shown = |name, kind, size, percent, degrees, side| Shown {
        name,
        stages: building(kind, size, percent).stages(percent),
        degrees,
        side,
        snow: false,
    };
    let kinds = BuildingTypeEnum::iter().filter(|kind| BUILDINGS.contains_key(kind));
    // As in the captures of docs/batiments.
    let mut all: Vec<_> = kinds
        .flat_map(|kind| [1, 3].map(|size| shown(format!("{kind:?} {size}"), kind, size, 100, -55.0, -1.0)))
        .collect();
    let forges = (0..12).map(|i| {
        let degrees = i as f32 * 30.0 + 5.0;
        let (sin, cos) = degrees.to_radians().sin_cos();
        let side = if cos < sin { 1.0 } else { -1.0 };
        shown("Forge 2".into(), BuildingTypeEnum::Forge, 2, 100, degrees, side)
    });
    let whole = [0, 1, 2, 3].map(|size| (size, 100)).into_iter();
    let sites = [1, 2, 3].into_iter().flat_map(|size| [15, 40, 60, 85].map(|percent| (size, percent)));
    let sites = whole.chain(sites).map(|(size, percent)| {
        shown(format!("Forge {size}, {percent} %"), BuildingTypeEnum::Forge, size, percent, -55.0, -1.0)
    });
    let lively = BUILDINGS.iter().filter(|(_, building)| {
        building.sizes.iter().flatten().any(|piece| piece.smoke.is_some() || piece.kind == PieceKind::Sails)
    });
    let mut lively: Vec<_> = lively.map(|(kind, _)| *kind).collect();
    lively.sort_by_key(|kind| kind.to_id());
    let at_work = lively.into_iter().map(|kind| {
        let mut shown = shown(format!("{kind:?} 3, au travail"), kind, 3, 100, -55.0, -1.0);
        shown.stages.iter_mut().for_each(|stage| stage.worked = true);
        shown
    });
    let snowy = BuildingTypeEnum::iter().filter(|kind| BUILDINGS.contains_key(kind)).map(|kind| {
        Shown { snow: true, ..shown(format!("{kind:?} 3, neige"), kind, 3, 100, -55.0, -1.0) }
    });
    let nothing = || Shown { name: String::new(), stages: vec![], degrees: 0.0, side: 1.0, snow: false };
    all.resize_with(6 * COLUMNS * ROWS, nothing);
    all.extend(forges);
    all.resize_with(7 * COLUMNS * ROWS, nothing);
    all.extend(sites);
    all.resize_with(8 * COLUMNS * ROWS, nothing);
    all.extend(at_work);
    all.resize_with(9 * COLUMNS * ROWS, nothing);
    all.extend(snowy);
    all
}

fn buildings(
    mut commands: Commands,
    atlas: Res<HouseAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HouseMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
    mut yard_materials: ResMut<Assets<YardMaterial>>,
    mut smoke_materials: ResMut<Assets<SmokeMaterial>>,
) {
    let grassland = [5.0 / 15.0, 5.0 / 15.0, 0.0];
    let house_material = materials.add(HouseMaterial::new(atlas.0.clone()));
    let shadow_material = shadow_materials.add(ShadowMaterial::default());
    let yard_material = yard_materials.add(YardMaterial::default());
    let smoke_material = smoke_materials.add(SmokeMaterial::default());
    for (i, Shown { name, stages, degrees, side, snow }) in shown().into_iter().enumerate() {
        if stages.is_empty() {
            continue;
        }
        let land = Land { origin: Vec2::ZERO, angle: degrees.to_radians(), side };
        let mut fold = Fold::new(snow);
        let mut laid = Laid::default();
        fold.building(&stages, land, grassland, 3, &mut laid);
        let foot = center(i) - Vec2::Y * 0.2 * CELL.y - to_world(land.at(0.0, 6.0));
        commands.spawn((
            Mesh2d(meshes.add(fold.into_mesh())),
            MeshMaterial2d(house_material.clone()),
            Transform::from_translation(foot.extend(-200.0)),
        ));
        commands.spawn((
            Mesh2d(meshes.add(shadows(laid.shadows))),
            MeshMaterial2d(shadow_material.clone()),
            Transform::from_translation(foot.extend(-300.0)),
        ));
        commands.spawn((
            Mesh2d(meshes.add(yards_mesh(laid.yards))),
            MeshMaterial2d(yard_material.clone()),
            Transform::from_translation(foot.extend(-350.0)),
        ));
        if !laid.sails.is_empty() {
            commands.spawn((
                Mesh2d(meshes.add(laid.sails.into_mesh())),
                MeshMaterial2d(house_material.clone()),
                Transform::from_translation(foot.extend(-200.0)),
            ));
        }
        if !laid.smokes.is_empty() {
            commands.spawn((
                Mesh2d(meshes.add(smokes_mesh(&laid.smokes))),
                MeshMaterial2d(smoke_material.clone()),
                Transform::from_translation(foot.extend(-190.0)),
            ));
        }
        commands.spawn((
            Text2d::new(name),
            TextFont { font_size: 13.0, ..default() },
            TextColor(Color::BLACK),
            Transform::from_translation((center(i) + Vec2::Y * 0.45 * CELL.y).extend(1.0))
                .with_scale(Vec3::splat(ZOOM)),
        ));
    }
}
