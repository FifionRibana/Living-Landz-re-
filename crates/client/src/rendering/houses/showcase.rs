//! Twelve houses, without a server.
//!
//! `cargo vitrine -- --houses` shows them; the wheel zooms.
//! `cargo vitrine -- --houses --images` saves them to `target/vitrine`, then quits.
//! `--far` puts them at the end of a map of 400 km.

use bevy::prelude::*;
use bevy::input::mouse::MouseWheel;
use bevy::render::view::window::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::sprite_render::Material2dPlugin;
use bevy::window::WindowResolution;
use shared::constants::METRES_PER_UNIT;

use super::atlas::{self, HouseAtlas};
use super::fold::{Fold, House, shadows};
use super::material::{HouseMaterial, ShadowMaterial};
use super::samples::{SCALE, twelve_houses};

/// World units per pixel at the scale of the capture.
const ZOOM: f32 = 1.0 / (SCALE * METRES_PER_UNIT);

/// What `--images` saves: file name, world units per pixel.
const IMAGES: Images = Images(&[
    ("houses", ZOOM),
    // The closest zoom of the game, then two and four times closer.
    ("houses_zoom_0.5", 0.5),
    ("houses_zoom_0.25", 0.25),
    ("houses_zoom_0.125", 0.125),
    ("houses_zoom_1", 1.0),
]);

/// File name, world units per pixel.
#[derive(Resource)]
pub struct Images(pub &'static [(&'static str, f32)]);

pub fn asked(option: &str) -> bool {
    std::env::args().any(|arg| arg == option)
}

fn origin() -> Vec2 {
    if asked("--far") { Vec2::new(390_000.0, 390_000.0) } else { Vec2::ZERO }
}

/// A window with the zoom, and nothing in it yet.
pub fn app(title: &str, images: Images) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: title.into(),
                    resolution: WindowResolution::new(1240, 820).with_scale_factor_override(1.0),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin { file_path: "../../assets".into(), ..default() }),
    )
    .insert_resource(images)
    .insert_resource(ClearColor(Color::srgb_u8(128, 150, 118)))
    .add_systems(Update, zoom);
    app
}

pub fn run() {
    let mut app = app("Living Landz : maisons", IMAGES);
    app.add_plugins((
        Material2dPlugin::<HouseMaterial>::default(),
        Material2dPlugin::<ShadowMaterial>::default(),
    ))
    .add_systems(Startup, (atlas::load, camera))
    .add_systems(
        Update,
        (atlas::join, houses.run_if(resource_added::<HouseAtlas>)),
    );
    if asked("--images") {
        app.add_systems(Update, save_images.run_if(resource_exists::<HouseAtlas>));
    }
    app.run();
}

/// Centred as in the capture, whose margins are 80 and 60 pixels.
fn camera(mut commands: Commands) {
    let center = origin() + Vec2::new(620.0 - 80.0, 60.0 - 410.0) * ZOOM;
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scale: ZOOM,
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_translation(center.extend(0.0)),
    ));
}

fn houses(
    mut commands: Commands,
    atlas: Res<HouseAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HouseMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
) {
    let mut fold = Fold::default();
    for house in twelve_houses() {
        fold.house(&house);
    }
    info!("12 houses, {} triangles", fold.triangles());
    commands.spawn((
        Mesh2d(meshes.add(fold.into_mesh())),
        MeshMaterial2d(materials.add(HouseMaterial::new(atlas.0.clone()))),
        Transform::from_translation(origin().extend(0.0)),
    ));
    commands.spawn((
        Mesh2d(meshes.add(shadows(twelve_houses().iter().map(House::shadow)))),
        MeshMaterial2d(shadow_materials.add(ShadowMaterial::default())),
        Transform::from_translation(origin().extend(-300.0)),
    ));
}

fn zoom(mut wheel: MessageReader<MouseWheel>, mut camera: Single<&mut Projection, With<Camera2d>>) {
    for event in wheel.read() {
        if let Projection::Orthographic(view) = camera.as_mut() {
            view.scale = (view.scale * (1.0 - 0.1 * event.y.clamp(-3.0, 3.0))).clamp(0.05, 4.0);
        }
    }
}

/// The name of the image being saved.
#[derive(Resource)]
pub struct CurrentImage(pub &'static str);

pub fn save_images(
    mut commands: Commands,
    images: Res<Images>,
    mut camera: Single<&mut Projection, With<Camera2d>>,
    mut frame: Local<usize>,
) {
    // Frames left to each picture, the first ones for the pipelines to be ready.
    const WAIT: usize = 40;
    let (current, rest) = (*frame / WAIT, *frame % WAIT);
    *frame += 1;
    let Some((name, scale)) = images.0.get(current) else { return };
    if rest == 0 && let Projection::Orthographic(view) = camera.as_mut() {
        view.scale = *scale;
        commands.insert_resource(CurrentImage(name));
    }
    if rest == WAIT - 1 {
        std::fs::create_dir_all("target/vitrine").expect("cannot create target/vitrine");
        let last = current + 1 == images.0.len();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(format!("target/vitrine/{name}.png")))
            .observe(move |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                if last {
                    exit.write(AppExit::Success);
                }
            });
    }
}
