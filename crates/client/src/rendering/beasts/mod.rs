//! The wild animals in sight, see docs/betes/regles.md. They are not entities: one mesh holds
//! all those on the screen, another their shadows, both made again at each frame. From farther, a
//! badge takes the place of each herd; under trees, a herd keeps its badge even from near. The tracks are a mesh too, made when they change.

mod atlas;
mod material;
#[cfg(feature = "showcase")]
pub mod showcase;
mod walk;

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::{AlphaMode2d, Material2dPlugin};
use shared::TerrainChunkId;
use shared::constants::{CHUNK_SIZE, METRES_PER_UNIT};
use shared::grid::{GridCell, GridConfig};
use shared::ground::in_water;
use shared::protocol::messages::WildlifeMsg;
use shared::wildlife::{Track, WILDLIFE, look};

use crate::camera::MainCamera;
use crate::networking::client::game_client::world_name;
use crate::rendering::houses::{self, BuiltGround, ShadowMaterial};
use crate::state::resources::{Flocks, Wildlife, WorldCache};
use crate::states::AppState;
use atlas::{BeastAtlas, Loading, Picture, Pose, picture};
use material::{BadgeMaterial, BeastMaterial};
use walk::{Beast, Walk};

/// World units per pixel from which badges take the place of the animals.
const BADGES_FROM: f32 = 1.5;
/// In pixels.
const BADGE_RADIUS: f32 = 15.0;
/// Of the animals, of their shadows, then of the tracks and the badges, above all that stands.
const Z: [f32; 4] = [-200.0, -300.0, -50.0, 12.0];
/// Nothing is drawn of a herd whose middle is farther from the edge of the screen, in world units.
const LARGEST_HERD: f32 = 160.0;

pub struct BeastsPlugin;

impl Plugin for BeastsPlugin {
    fn build(&self, app: &mut App) {
        drawing(app, in_state(AppState::InGame));
        app.add_systems(OnExit(AppState::InGame), |mut wildlife: ResMut<Wildlife>, mut flocks: ResMut<Flocks>| {
            wildlife.0 = default();
            flocks.0 = default();
        });
    }
}

/// Without the rest of the game, for the showcase.
fn drawing<M>(app: &mut App, playing: impl SystemCondition<M> + Clone) {
    app.add_plugins((Material2dPlugin::<BeastMaterial>::default(), Material2dPlugin::<BadgeMaterial>::default()))
        .init_resource::<Wildlife>()
        .init_resource::<Flocks>()
        .init_resource::<Walks>()
        .add_systems(Startup, atlas::load)
        .add_systems(
            Update,
            (
                atlas::finish.run_if(resource_exists::<Loading>),
                spawn_layers.run_if(resource_added::<BeastAtlas>),
                follow.run_if(resource_changed::<Wildlife>),
                (draw_herds, draw_tracks).run_if(playing),
            )
                .chain(),
        );
}

/// The herds drawn, by their number.
#[derive(Resource, Default)]
struct Walks(HashMap<u64, Walk>);

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Layer {
    Beasts,
    Shadows,
    Badges,
    Tracks,
}

fn spawn_layers(
    mut commands: Commands,
    atlas: Res<BeastAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut beasts: ResMut<Assets<BeastMaterial>>,
    mut badges: ResMut<Assets<BadgeMaterial>>,
    mut shadows: ResMut<Assets<ShadowMaterial>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
) {
    let mut layer = |layer: Layer, z: f32| {
        let mesh = Mesh2d(meshes.add(Triangles::default().into_mesh()));
        // Its box would be that of the first mesh.
        (Name::new(format!("{layer:?}")), layer, mesh, Transform::from_xyz(0.0, 0.0, z), Visibility::Hidden, NoFrustumCulling)
    };
    let atlas = &atlas.0;
    commands.spawn((layer(Layer::Beasts, Z[0]), MeshMaterial2d(beasts.add(BeastMaterial { atlas: atlas.clone() }))));
    // Lighter than those of the trees: they would hide the legs.
    let shadow = ShadowMaterial { color: ShadowMaterial::default().color.with_alpha(0.36) };
    commands.spawn((layer(Layer::Shadows, Z[1]), MeshMaterial2d(shadows.add(shadow))));
    let plain = ColorMaterial { alpha_mode: AlphaMode2d::Blend, ..default() };
    commands.spawn((layer(Layer::Tracks, Z[2]), MeshMaterial2d(colors.add(plain))));
    commands.spawn((layer(Layer::Badges, Z[3]), MeshMaterial2d(badges.add(BadgeMaterial { atlas: atlas.clone() }))));
}

/// The server told something new: the herds go on from where they are drawn.
fn follow(
    wildlife: Res<Wildlife>,
    mut walks: ResMut<Walks>,
    grid: Res<GridConfig>,
    cache: Option<Res<WorldCache>>,
    built: Option<Res<BuiltGround>>,
) {
    let center = |cell: GridCell| grid.layout.hex_to_world_pos(cell.to_hex());
    let map = world_name();
    let free = |p: Vec2| {
        let at = (p / CHUNK_SIZE).floor().as_ivec2();
        let chunk = TerrainChunkId { x: at.x, y: at.y };
        let terrain = cache.as_ref().and_then(|cache| cache.get_terrain(&map, &chunk));
        !terrain.is_some_and(|terrain| in_water(&terrain.sdf_data, &chunk, p))
            && !built.as_ref().is_some_and(|built| built.contains(p))
    };
    let now = now();
    walks.0.retain(|_, walk| !walk.is_lost(now));
    let WildlifeMsg { herds, .. } = &wildlife.0;
    for view in herds {
        let centers = [center(view.from), center(view.cell)];
        if let Some(walk) = walks.0.get_mut(&view.id) {
            walk.follow(view.clone(), centers, free, now);
        } else if let Some(look) = look(view.species) {
            walks.0.insert(view.id, Walk::new(view.clone(), look, centers, free, now));
        }
    }
    for (id, walk) in &mut walks.0 {
        if !herds.iter().any(|view| view.id == *id) {
            walk.lose(now);
        }
    }
}

type Layers<'w, 's> =
    Query<'w, 's, (&'static Layer, &'static Mesh2d, &'static mut Transform, &'static mut Visibility), Without<MainCamera>>;
type View<'w, 's> = Query<'w, 's, (&'static Camera, &'static Projection, &'static Transform), With<MainCamera>>;

fn draw_herds(
    walks: Res<Walks>,
    grid: Res<GridConfig>,
    cache: Option<Res<WorldCache>>,
    view: View,
    mut layers: Layers,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some((center, half, scale)) = seen(&view) else { return };
    let now = now();
    // By number: the order of a map changes, and one badge must not blink over another.
    let mut near: Vec<&Walk> = walks
        .0
        .values()
        .filter(|walk| ((walk.middle(now) - center).abs() - half).max_element() < LARGEST_HERD)
        .filter(|walk| walk.shown(now) > 0.0)
        .collect();
    near.sort_unstable_by_key(|walk| walk.view.id);
    let from_afar = scale >= BADGES_FROM;
    let hidden = |walk: &&Walk| {
        let cell = GridCell::from_hex(&grid.layout.world_pos_to_hex(walk.middle(now)));
        cache.as_ref().is_some_and(|cache| cache.is_wooded(&cell))
    };
    let told: Vec<&Walk> = near.iter().copied().filter(|walk| from_afar || hidden(walk)).collect();
    for (layer, mesh, mut place, mut visibility) in &mut layers {
        let wanted = match layer {
            Layer::Tracks => continue,
            Layer::Badges => !told.is_empty() && houses::shown(scale) > 0.0,
            Layer::Beasts | Layer::Shadows => !near.is_empty() && !from_afar,
        };
        let wanted = if wanted { Visibility::Inherited } else { Visibility::Hidden };
        visibility.set_if_neq(wanted);
        if wanted == Visibility::Hidden {
            continue;
        }
        place.translation = center.extend(place.translation.z);
        let triangles = match layer {
            Layer::Badges => badges(&told, center, scale, now),
            Layer::Shadows => shadows(&near, center, now),
            _ => beasts(&near, center, now),
        };
        let _ = meshes.insert(&mesh.0, triangles.into_mesh());
    }
}

/// The middle of the screen, half of its size, and its zoom.
fn seen(view: &View) -> Option<(Vec2, Vec2, f32)> {
    let (camera, Projection::Orthographic(projection), at) = view.single().ok()? else { return None };
    let center = at.translation.truncate().round();
    Some((center, camera.logical_viewport_size()? / 2.0 * projection.scale, projection.scale))
}

#[derive(Default)]
struct Triangles {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Triangles {
    /// The corners go around, the first one shared by all the triangles.
    fn fan(&mut self, corners: impl IntoIterator<Item = ([f32; 3], [f32; 2], [f32; 4])>) {
        let first = self.positions.len() as u32;
        for (position, uv, color) in corners {
            self.positions.push(position);
            self.uvs.push(uv);
            self.colors.push(color);
        }
        let last = self.positions.len() as u32;
        self.indices.extend((first + 1..last - 1).flat_map(|i| [first, i, i + 1]));
    }

    fn into_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Around `origin`: a map of 400 km leaves too few decimals.
fn beasts(walks: &[&Walk], origin: Vec2, now: f64) -> Triangles {
    let mut all = Triangles::default();
    for walk in walks {
        walk.beasts(now).for_each(|one| beast(&mut all, walk.slug(), one, origin, walk.shown(now)));
    }
    all
}

fn beast(all: &mut Triangles, slug: &str, Beast { foot, pose, mirrored }: Beast, origin: Vec2, shown: f32) {
    let Some(Picture { uv: [left, top, right, bottom], size, foot: below }) = picture(slug, pose) else { return };
    let scale = WILDLIFE.draw_scale / METRES_PER_UNIT;
    let (u0, u1, x) = if mirrored { (right, left, size.x - below.x) } else { (left, right, below.x) };
    let p = foot - origin;
    let [x0, x1] = [p.x - x * scale, p.x + (size.x - x) * scale];
    let [y0, y1] = [-below.y * scale, (size.y - below.y) * scale];
    // z is minus the height above the foot, see ground_depth.wgsl.
    all.fan(
        [(x0, y0, u0, bottom), (x1, y0, u1, bottom), (x1, y1, u1, top), (x0, y1, u0, top)]
            .map(|(x, y, u, v)| ([x, p.y + y, -y], [*u, *v], [1.0, 1.0, 1.0, shown])),
    );
}

/// A flat ellipse at each foot.
fn shadows(walks: &[&Walk], origin: Vec2, now: f64) -> Triangles {
    const SIDES: usize = 12;
    let round: [Vec2; SIDES] = std::array::from_fn(|i| Vec2::from_angle(i as f32 / SIDES as f32 * TAU));
    let mut all = Triangles::default();
    // All of them have the same colour: a herd half shown has none yet.
    for walk in walks.iter().filter(|walk| walk.shown(now) > 0.5) {
        let size = Vec2::new(0.55, 0.2) * walk.length() / METRES_PER_UNIT;
        for beast in walk.beasts(now) {
            let p = beast.foot - origin;
            all.fan(round.map(|corner| ((p + corner * size).extend(0.0).to_array(), [0.0; 2], [1.0; 4])));
        }
    }
    all
}

/// A disc with the animal in it, always as large on the screen. Those of a same cell stand side by
/// side.
fn badges(walks: &[&Walk], origin: Vec2, scale: f32, now: f64) -> Triangles {
    let mut all = Triangles::default();
    let radius = BADGE_RADIUS * scale;
    for (i, walk) in walks.iter().enumerate() {
        let shown = walk.shown(now) * houses::shown(scale);
        let beside = walks[..i].iter().filter(|other| other.view.cell == walk.view.cell).count();
        let p = walk.middle(now) - origin + Vec2::new(beside as f32 * 2.0 * radius, 0.0);
        let corners = [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)];
        all.fan(corners.map(|at| ((p + at * radius).extend(0.0).to_array(), [0.0; 2], [at.x, at.y, 1.0, shown])));
        let Some(Picture { uv: [left, top, right, bottom], size, .. }) = picture(walk.slug(), Pose::Stand) else {
            continue;
        };
        // It fills the disc but for its outline.
        let half = size / size.length() * radius * 0.84;
        all.fan(corners.map(|at| {
            let uv = [if at.x < 0.0 { *left } else { *right }, if at.y < 0.0 { *bottom } else { *top }];
            ((p + at * half).extend(0.0).to_array(), uv, [0.0, 0.0, 0.0, shown])
        }));
    }
    all
}

/// Made again when they change, when the zoom does, and each minute as they grow old.
fn draw_tracks(
    wildlife: Res<Wildlife>,
    grid: Res<GridConfig>,
    view: View,
    mut layers: Layers,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<(f32, u64)>,
) {
    let Some((center, _, scale)) = seen(&view) else { return };
    let drawn = (scale, (now() / 60.0) as u64);
    if !wildlife.is_changed() && *last == drawn {
        return;
    }
    *last = drawn;
    let Some((_, mesh, mut place, mut visibility)) = layers.iter_mut().find(|(layer, ..)| **layer == Layer::Tracks)
    else {
        return;
    };
    let tracks = &wildlife.0.tracks;
    let wanted = !tracks.is_empty() && houses::shown(scale) > 0.0;
    visibility.set_if_neq(if wanted { Visibility::Inherited } else { Visibility::Hidden });
    if wanted {
        place.translation = center.extend(place.translation.z);
        let cells = |cell: GridCell| grid.layout.hex_to_world_pos(cell.to_hex()) - center;
        let _ = meshes.insert(&mesh.0, prints(tracks, cells, scale, now()).into_mesh());
    }
}

/// Small darts along the way, which point where the herd went and grow pale with time.
fn prints(tracks: &[Track], center: impl Fn(GridCell) -> Vec2, scale: f32, now: f64) -> Triangles {
    let mut all = Triangles::default();
    let size = scale.max(0.8) * 3.0;
    let [r, g, b, _] = crate::ui::theme::TEXT.to_linear().to_f32_array();
    for track in tracks {
        // A part nobody reads makes two tracks of one.
        for steps in track.steps.chunk_by(|(a, _), (b, _)| a.to_hex().unsigned_distance_to(b.to_hex()) == 1) {
            let cells: Vec<Vec2> = steps.iter().map(|(cell, _)| center(*cell)).collect();
            for (i, (at, left)) in cells.iter().zip(steps.iter().map(|(_, left)| left)).enumerate() {
                // From the edge of the cell to the other one, around the middle.
                let from = if i > 0 { cells[i - 1].midpoint(*at) } else { *at };
                let to = cells.get(i + 1).map_or(*at, |next| at.midpoint(*next));
                let hours = ((now - left) / 3600.0).max(0.0) as f32;
                let color = [r, g, b, houses::shown(scale) * (0.85 * 0.5f32.powf(hours / 3.0)).max(0.15)];
                let darts = ((from.distance(*at) + at.distance(to)) / (size * 2.6)) as usize;
                for dart in 0..darts {
                    let t = (dart as f32 + 0.5) / darts as f32;
                    let (before, after) = (from.lerp(*at, t), at.lerp(to, t));
                    let way = (after - before).normalize_or(Vec2::X) * size;
                    let side = way.perp() * if dart % 2 == 0 { 0.45 } else { -0.45 };
                    let p = before.lerp(after, t) + side;
                    let corners = [p + way * 0.7, p + side * 0.8 - way * 0.5, p - side * 0.8 - way * 0.5];
                    all.fan(corners.map(|p| (p.extend(0.0).to_array(), [0.0; 2], color)));
                }
            }
        }
    }
    all
}

/// In seconds since 1970, with its decimals.
fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |time| time.as_secs_f64())
}
