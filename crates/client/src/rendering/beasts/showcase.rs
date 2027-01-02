//! The animals, without a server: the 21 species in their poses, the herds of
//! docs/betes/captures/2_six_scenes.jpg, then some that walk from cell to cell with their tracks.
//!
//! `cargo vitrine -- --beasts` shows them; the wheel zooms, the left and right arrows change page.
//! `--images` saves them to `target/vitrine`, then quits.
//! `--bench` walks 300 animals, then none, and tells the time of a frame.
//! `--far` puts them at the end of a map of 400 km.

use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use bevy::window::PresentMode;
use shared::ground::{chance, to_world};
use shared::wildlife::{Eye, Herd, HerdView, LOOKS, Look, Mood};

use super::*;
use crate::grid::systems::setup_grid_config;
use crate::rendering::houses::showcase::{CurrentImage, Images, app, asked, save_images};

/// World units per pixel at the scale of the captures 1 and 2.
const SPECIES_ZOOM: f32 = 1.0 / (9.0 * METRES_PER_UNIT);
const SCENE_ZOOM: f32 = 1.0 / (5.0 * METRES_PER_UNIT);

const IMAGES: Images = Images(&[
    ("beasts_1_species", SPECIES_ZOOM),
    ("beasts_2_deer", SCENE_ZOOM),
    ("beasts_3_wolves", SCENE_ZOOM),
    ("beasts_4_boars", SCENE_ZOOM),
    ("beasts_5_bear", SCENE_ZOOM),
    ("beasts_6_reindeer", SCENE_ZOOM),
    ("beasts_7_savanna", SCENE_ZOOM),
    ("beasts_8_walk_0.5", 0.5),
    ("beasts_8_walk_1", 1.0),
    ("beasts_8_walk_2", 2.0),
]);
const PAGES: usize = 8;

/// Seconds to cross a cell on the last page.
const TRAVEL: f64 = 12.0;
/// Animals and herds of the bench.
const MANY: [u16; 2] = [30, 10];

/// The herds of a scene: species, number, place from the middle of the screen in metres across
/// and down, heading, mood.
type Scene = &'static [(&'static str, u16, [f32; 2], f32, Mood)];
const SCENES: [Scene; 6] = [
    &[("redDeer", 9, [0.0, 10.0], 0.4, Mood::Graze), ("hare", 2, [-50.0, 50.0], 0.0, Mood::Graze)],
    &[("wolf", 6, [-15.0, -20.0], -0.3, Mood::Roam), ("sheep", 34, [44.0, 18.0], 0.0, Mood::Graze)],
    &[("boar", 7, [5.0, 15.0], 2.6, Mood::Graze)],
    &[("bear", 1, [-15.0, 10.0], 1.0, Mood::Graze), ("fox", 1, [38.0, 48.0], 2.2, Mood::Roam)],
    &[("reindeer", 60, [0.0, 0.0], -0.75, Mood::Roam)],
    &[
        ("elephant", 6, [-35.0, -10.0], 0.2, Mood::Roam),
        ("antelope", 18, [38.0, 25.0], 0.0, Mood::Graze),
        ("buffalo", 9, [20.0, -60.0], 0.0, Mood::Graze),
    ],
];

#[derive(Resource, Default, PartialEq)]
struct Page(usize);

/// Those of the last page.
#[derive(Resource, Default)]
struct Wandering(Vec<Herd>);

pub fn run() {
    let mut app = app("Living Landz : bêtes", IMAGES);
    drawing(&mut app, || true);
    app.add_plugins(Material2dPlugin::<ShadowMaterial>::default())
        .init_resource::<Page>()
        .init_resource::<Wandering>()
        .add_systems(Startup, (camera, setup_grid_config))
        .add_systems(Update, show.after(spawn_layers).before(follow).run_if(resource_exists::<BeastAtlas>).run_if(resource_changed::<Page>.or(resource_added::<BeastAtlas>)));
    if asked("--bench") {
        app.insert_resource(Page(PAGES)).add_systems(Update, (wander, bench).run_if(resource_exists::<BeastAtlas>));
    } else {
        app.add_systems(Update, (turn_page, wander.run_if(|page: Res<Page>| page.0 == PAGES - 1)));
    }
    if asked("--images") {
        app.add_systems(Update, save_images.run_if(resource_exists::<BeastAtlas>).before(turn_page));
    }
    app.run();
}

fn origin() -> Vec2 {
    if asked("--far") { Vec2::new(390_000.0, 390_000.0) } else { Vec2::ZERO }
}

fn camera(mut commands: Commands) {
    let scale = if asked("--bench") { 1.0 } else { SPECIES_ZOOM };
    let view = OrthographicProjection { scale, ..OrthographicProjection::default_2d() };
    let at = Transform::from_translation(origin().extend(0.0));
    commands.spawn((Camera2d, MainCamera, Projection::Orthographic(view), at));
}

fn turn_page(
    keys: Res<ButtonInput<KeyCode>>,
    image: Option<Res<CurrentImage>>,
    mut page: ResMut<Page>,
    mut camera: Single<&mut Projection, With<Camera2d>>,
) {
    let of_image = image.and_then(|image| image.0.split('_').nth(1)?.parse::<usize>().ok());
    let step = keys.just_pressed(KeyCode::ArrowRight) as usize + (PAGES - 1) * keys.just_pressed(KeyCode::ArrowLeft) as usize;
    let wanted = Page(of_image.map_or((page.0 + step) % PAGES, |number| number - 1));
    if step > 0 && let Projection::Orthographic(view) = camera.as_mut() {
        view.scale = [SPECIES_ZOOM, SCENE_ZOOM, 1.0][usize::from(wanted.0 > 0) + usize::from(wanted.0 == PAGES - 1)];
    }
    page.set_if_neq(wanted);
}

/// Of a species, by its slug.
fn of(slug: &str) -> &'static Look {
    LOOKS.iter().find(|look| look.slug == slug).expect("a known species")
}

fn still(id: u64, count: u16, mood: Mood) -> HerdView {
    let cell = GridCell { q: 0, r: 0 };
    HerdView { id, species: 0, count, from: cell, cell, mood, left_at: 0.0, arrives_at: 0.0 }
}

#[derive(Component)]
struct Species;

fn show(
    mut commands: Commands,
    page: Res<Page>,
    mut walks: ResMut<Walks>,
    mut wildlife: ResMut<Wildlife>,
    mut wandering: ResMut<Wandering>,
    layers: Query<(&Layer, &MeshMaterial2d<BeastMaterial>)>,
    species: Query<Entity, With<Species>>,
    grid: Res<GridConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    walks.0.clear();
    // The herds of a scene are not told by the server: it would lose them.
    wildlife.bypass_change_detection().0 = default();
    species.iter().for_each(|entity| commands.entity(entity).despawn());
    if page.0 == 0 {
        // Three columns, as in the capture.
        let mut all = Triangles::default();
        for (i, look) in LOOKS.iter().enumerate() {
            for (j, pose) in [Pose::Stand, Pose::Graze, Pose::Walk1, Pose::Walk2].into_iter().enumerate() {
                let at = Vec2::new((i % 3) as f32 * 410.0 - 560.0 + j as f32 * 100.0, 300.0 - (i / 3) as f32 * 112.0);
                // Smaller than in the game for the elephant to hold between the others.
                beast(&mut all, &look.slug, Beast { foot: at * SPECIES_ZOOM, pose, mirrored: false }, Vec2::ZERO, 1.0);
            }
        }
        let Some((_, material)) = layers.iter().next() else { return };
        let at = Transform::from_translation(origin().extend(Z[0]));
        commands.spawn((Species, Mesh2d(meshes.add(all.into_mesh())), material.clone(), at));
    } else if let Some(scene) = SCENES.get(page.0 - 1) {
        for (i, (slug, count, [across, down], heading, mood)) in scene.iter().enumerate() {
            let ground = Vec2::new(down + across, down - across) / 2.0;
            let to = origin() + to_world(ground);
            let mut view = still(page.0 as u64 * 10 + i as u64, *count, *mood);
            let mut from = to;
            if *mood == Mood::Roam {
                // Slow enough to be there for the image.
                from -= to_world(Vec2::from_angle(*heading));
                (view.left_at, view.arrives_at) = (now(), now() + 60.0);
            }
            walks.0.insert(view.id, Walk::new(view, of(slug), [from, to], |_| true, now() - 10.0));
        }
    } else {
        let grid_cell = |i: u64| {
            let [column, row] = [1, 2].map(|key| ((chance(&[i as i64, key]) - 0.5) * 12.0) as i32);
            GridCell { q: column, r: row - column.div_euclid(2) }
        };
        let many = page.0 == PAGES;
        let herds = if many { u64::from(MANY[1]) } else { 9 };
        wandering.0 = (0..herds)
            .map(|i| Herd {
                id: i + 1,
                species: 1 + (i % 9) as i16,
                count: if many { MANY[0] } else { [6, 1, 1, 9, 7, 2, 12, 11, 30][i as usize] },
                cell: grid_cell(i),
                den: grid_cell(i),
                hunger: 0.5,
                mood: Mood::Roam,
                trace: vec![],
                avoids: vec![],
                arrives_at: now() + TRAVEL * f64::from(chance(&[i as i64])),
                hunts_at: 0.0,
            })
            .collect();
        if !many {
            // Some have walked for a while.
            for _ in 0..8 {
                wandering.0.iter_mut().for_each(hop);
            }
            wandering.0.iter_mut().for_each(|herd| herd.arrives_at = now() + 0.5 * TRAVEL);
        }
        wildlife.0 = told(&wandering.0);
        for view in &wildlife.0.herds {
            let centers = [view.from, view.cell].map(|cell| grid.layout.hex_to_world_pos(cell.to_hex()));
            let look = look(view.species).expect("a wild animal");
            walks.0.insert(view.id, Walk::new(view.clone(), look, centers, |_| true, now() - 10.0));
        }
    }
}

/// To a cell around, mostly straight on.
fn hop(herd: &mut Herd) {
    let turn = (herd.id as usize + (chance(&[herd.id as i64, herd.trace.len() as i64, herd.cell.q as i64]) * 3.0) as usize) % 6;
    herd.go(herd.cell.neighbors()[turn], Mood::Roam);
}

fn told(herds: &[Herd]) -> WildlifeMsg {
    let eyes = [Eye { cell: GridCell { q: 0, r: 0 }, perception: 11, reads_tracks: true }];
    WildlifeMsg {
        herds: herds.iter().map(|herd| herd.view(TRAVEL)).collect(),
        tracks: herds.iter().filter_map(|herd| herd.track(&eyes, 600.0)).collect(),
        wolf_moon: false,
    }
}

/// The herds that have arrived go on, as the server would tell.
fn wander(mut herds: ResMut<Wandering>, mut wildlife: ResMut<Wildlife>) {
    let now = now();
    let mut moved = false;
    for herd in herds.0.iter_mut().filter(|herd| herd.arrives_at <= now) {
        hop(herd);
        herd.arrives_at = now + TRAVEL;
        moved = true;
    }
    if moved {
        wildlife.0 = told(&herds.0);
    }
}

/// Half the time with the animals, half without: the difference is what they cost.
fn bench(
    time: Res<Time<Real>>,
    mut window: Single<&mut Window>,
    mut herds: ResMut<Wandering>,
    mut wildlife: ResMut<Wildlife>,
    mut exit: MessageWriter<AppExit>,
    mut frames: Local<Vec<f32>>,
    mut with_beasts: Local<Option<f32>>,
) {
    /// The first ones are spent on the pipelines, and on those that fade.
    const SKIPPED: usize = 60;
    const FRAMES: usize = 660;
    window.present_mode = PresentMode::AutoNoVsync;
    frames.push(time.delta_secs() * 1000.0);
    if frames.len() < FRAMES && (frames.len() < 2 * SKIPPED || frames[SKIPPED..].iter().sum::<f32>() < 10_000.0) {
        return;
    }
    let measured = &frames[SKIPPED..];
    let mean = measured.iter().sum::<f32>() / measured.len() as f32;
    frames.clear();
    if let Some(beasts) = *with_beasts {
        info!("A frame: {beasts:.2} ms with {} animals, {mean:.2} ms without", MANY[0] * MANY[1]);
        exit.write(AppExit::Success);
    } else {
        *with_beasts = Some(mean);
        herds.0.clear();
        wildlife.0 = default();
    }
}
