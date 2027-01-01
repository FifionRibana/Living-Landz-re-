//! The trees of the forests, see docs/arbres/regles.md, those of the orchards and the hedges,
//! see docs/champs/regles.md. They are not entities: one mesh holds all those of a chunk,
//! another their shadows.

mod atlas;
pub mod fields;
mod layout;
mod material;
#[cfg(feature = "showcase")]
pub mod showcase;

pub use atlas::with_mipmaps;

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use hexx::HexLayout;
use shared::constants::{CHUNK_SIZE, METRES_PER_UNIT};
use shared::grid::{GridCell, GridConfig};
use shared::ground::in_water;
use shared::{Forest, StreetData, TerrainChunkId};

use crate::camera::MainCamera;
use crate::rendering::cliff::is_steep;
use crate::rendering::houses::{self, BuiltGround, ShadowMaterial};
use crate::rendering::river::{RiverBeds, spawn_rivers};
use crate::rendering::terrain::components::Terrain;
use crate::rendering::terrain::systems::biome_at;
use crate::state::resources::{GameDataCache, WorldCache};
use crate::states::AppState;
use crate::ui::debug::layer_state::{DebugLayer, DebugLayerVisibility};
use crate::ui::screens::clock::Season;
use self::fields::{Plot, Plots};
use atlas::{Loading, Picture, Pictures, TreeAtlas, TreeSeason, pictures};
use layout::Tree;
use material::TreeMaterial;

/// Chunks built in one frame, at most.
const PER_FRAME: usize = 2;
/// Kept free between a trunk and the edge of a street, in world units.
const STREET_MARGIN: f32 = 2.5;

pub struct TreesPlugin;

impl Plugin for TreesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<TreeMaterial>::default())
            .insert_resource(TreeSeason(Season::today()))
            .init_resource::<Plots>()
            // From the start, for the trees to be ready with the game.
            .add_systems(
                Update,
                (
                    follow_calendar,
                    atlas::load.run_if(resource_changed::<TreeSeason>),
                    atlas::join.run_if(resource_exists::<Loading>),
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    fields::follow_fields,
                    build_chunks
                        .after(fields::follow_fields)
                        .run_if(resource_exists::<TreeAtlas>)
                        .after(houses::build_chunks)
                        .after(spawn_rivers),
                    fade.after(build_chunks),
                )
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

/// The trees of a chunk. A chunk without a tree has its entity too, so that it is not tried
/// again. Their shadows are its child.
#[derive(Component)]
pub struct TreeChunk {
    pub id: TerrainChunkId,
}

fn follow_calendar(mut season: ResMut<TreeSeason>) {
    season.set_if_neq(TreeSeason(Season::today()));
}

type Materials = (Handle<TreeMaterial>, Handle<ShadowMaterial>);

/// Plants the chunks that have none yet, and again those whose ground changed.
#[allow(clippy::too_many_arguments)]
fn build_chunks(
    mut commands: Commands,
    mut cache: Option<ResMut<WorldCache>>,
    atlas: Res<TreeAtlas>,
    game: Res<GameDataCache>,
    grid: Res<GridConfig>,
    built: Res<BuiltGround>,
    rivers: Res<RiverBeds>,
    plots: Res<Plots>,
    terrains: Query<&Terrain>,
    chunks: Query<(Entity, &TreeChunk)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut tree_materials: ResMut<Assets<TreeMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
    mut materials: Local<Option<Materials>>,
) {
    let Some(cache) = cache.as_mut().map(|c| c.bypass_change_detection()) else { return };
    // It gives the slopes, and the rivers are read with it.
    if cache.get_terrain_global().is_none() {
        return;
    }
    let planted: HashMap<_, _> = chunks.iter().map(|(entity, chunk)| (chunk.id, entity)).collect();
    let waiting: Vec<&Terrain> = terrains
        .iter()
        .filter(|t| !planted.contains_key(&t.id) || cache.changed_ground().contains(&t.id))
        .take(PER_FRAME)
        .collect();
    if waiting.is_empty() {
        return;
    }

    let (tree_material, shadow_material) = materials
        .get_or_insert_with(|| {
            (
                tree_materials.add(TreeMaterial::new(atlas.0.clone())),
                shadow_materials.add(ShadowMaterial::default()),
            )
        })
        .clone();
    let slugs: HashMap<i16, &str> = game.tree_species.iter().map(|s| (s.id, s.slug.as_str())).collect();
    for Terrain { name, id, .. } in waiting {
        let Some(terrain) = cache.get_terrain(name, id) else { continue };
        let started = std::time::Instant::now();
        let origin = Vec2::new(id.x as f32, id.y as f32) * CHUNK_SIZE;
        let streets = cache.streets_for_chunk(id);
        let steep = |p| cache.get_terrain_global().is_some_and(|map| is_steep(map, p));
        let free = |p| {
            !in_water(&terrain.sdf_data, id, p)
                && !built.contains(p)
                && !rivers.contains(p)
                && !streets.iter().any(|street| on_street(street, p))
                && !steep(p)
        };
        let mut trees: Vec<Standing> = cache
            .forests_for_chunk(id)
            .iter()
            .flat_map(|(cell, forest)| standing(&grid.layout, *cell, forest, &slugs))
            .chain(cultivated(&grid.layout, *id, &plots.0, streets, &slugs))
            .filter(|tree| free(tree.foot))
            .collect();
        for tree in &mut trees {
            tree.ground = biome_at(cache, tree.foot);
            tree.foot -= origin;
        }

        if let Some(entity) = planted.get(id) {
            commands.entity(*entity).despawn();
        }
        let mut chunk = commands.spawn((
            Name::new(format!("Trees_{}_{}", id.x, id.y)),
            TreeChunk { id: *id },
            Transform::from_translation(origin.extend(-200.0)),
            Visibility::default(),
        ));
        if !trees.is_empty() {
            let (tree_mesh, shadow_mesh) = into_meshes(&mut trees);
            chunk
                .insert((Mesh2d(meshes.add(tree_mesh)), MeshMaterial2d(tree_material.clone())))
                // With those of the houses, before what stands on the ground.
                .with_child((
                    Mesh2d(meshes.add(shadow_mesh)),
                    MeshMaterial2d(shadow_material.clone()),
                    Transform::from_xyz(0.0, 0.0, -100.0),
                ));
        }
        debug!(
            "Trees of chunk ({},{}): {} in {:.1} ms",
            id.x,
            id.y,
            trees.len(),
            started.elapsed().as_secs_f32() * 1000.0
        );
        cache.ground_is_planted(id);
    }
}

/// Whether a point is on a street, or just against it.
fn on_street(street: &StreetData, p: Vec2) -> bool {
    let reach = street.width / 2.0 + STREET_MARGIN;
    street.points.windows(2).any(|w| near_segment(p, w[0].into(), w[1].into(), reach))
}

/// Whether a point is closer to a segment than a distance.
pub fn near_segment(p: Vec2, a: Vec2, b: Vec2, distance: f32) -> bool {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance_squared(a + along * t) < distance * distance
}

/// Fades the trees from far away, as the houses, then hides them.
fn fade(
    layers: Res<DebugLayerVisibility>,
    camera: Query<&Projection, With<MainCamera>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
    mut chunks: Query<&mut Visibility, With<TreeChunk>>,
) {
    let Ok(Projection::Orthographic(view)) = camera.single() else { return };
    let shown = houses::shown(view.scale);
    if materials.iter().any(|(_, material)| material.params.shown != shown) {
        materials.iter_mut().for_each(|(_, material)| material.params.shown = shown);
    }
    let visible = shown > 0.0 && layers.is_visible(DebugLayer::Trees);
    let wanted = if visible { Visibility::Inherited } else { Visibility::Hidden };
    for mut visibility in &mut chunks {
        visibility.set_if_neq(wanted);
    }
}

/// A tree ready to be drawn. Lengths in world units.
struct Standing {
    foot: Vec2,
    picture: Picture,
    mirrored: bool,
    /// Of the picture, per metre.
    scale: f32,
    shade: f32,
    /// See [`biome_at`].
    ground: [f32; 3],
}

impl Standing {
    fn new(tree: Tree, pictures: &Pictures) -> Self {
        Self {
            foot: tree.foot,
            picture: pictures[tree.age as usize][tree.variant],
            mirrored: tree.mirrored,
            scale: tree.size / METRES_PER_UNIT,
            shade: tree.shade,
            ground: [0.0; 3],
        }
    }
}

fn standing(layout: &HexLayout, cell: GridCell, forest: &Forest, slugs: &HashMap<i16, &str>) -> Vec<Standing> {
    let painted: [Option<&Pictures>; 3] = forest.species.map(|id| pictures(slugs.get(&id)?));
    layout::trees(layout, cell, forest)
        .into_iter()
        .filter_map(|tree| Some(Standing::new(tree, painted[tree.species]?)))
        .collect()
}

/// The trees of the orchards of a chunk, and its hedges.
fn cultivated(
    layout: &HexLayout,
    chunk: TerrainChunkId,
    plots: &HashMap<GridCell, Plot>,
    streets: &[StreetData],
    slugs: &HashMap<i16, &str>,
) -> Vec<Standing> {
    let to_street = |p| fields::to_street(streets, p);
    let mut all = Vec::new();
    for cell in fields::cells(layout, plots, chunk) {
        let species = plots.get(&cell).and_then(|plot| slugs.get(&plot.orchard?.species));
        if let Some(pictures) = species.and_then(|slug| pictures(slug)) {
            let trees = fields::rows(layout, cell, plots, to_street);
            all.extend(trees.into_iter().map(|tree| Standing::new(tree, pictures)));
        }
        if let Some(pictures) = pictures(fields::HEDGE) {
            let bushes = fields::hedges(layout, cell, plots, to_street);
            all.extend(bushes.into_iter().map(|bush| Standing::new(bush, pictures)));
        }
    }
    all
}

/// The trees, those in front first, and their shadows.
fn into_meshes(trees: &mut [Standing]) -> (Mesh, Mesh) {
    trees.sort_by(|a, b| a.foot.y.total_cmp(&b.foot.y));
    let (mut positions, mut uvs, mut colors, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for tree in trees.iter() {
        let Picture { layer, uv: [left, top, right, bottom], width, height, foot } = tree.picture;
        let foot = if tree.mirrored { width - foot } else { foot };
        let (u0, u1) = if tree.mirrored { (right, left) } else { (left, right) };
        let [x0, x1] = [-foot, width - foot].map(|x| tree.foot.x + x * tree.scale);
        let first = positions.len() as u32;
        // z is minus the height above the foot, see ground_depth.wgsl.
        let top_y = height * tree.scale;
        for (x, y, u, v) in [(x0, 0.0, u0, bottom), (x1, 0.0, u1, bottom), (x1, top_y, u1, top), (x0, top_y, u0, top)] {
            positions.push([x, tree.foot.y + y, -y]);
            uvs.push([u, v]);
            let [a, b, blend] = tree.ground;
            let biomes = (a * 15.0).round() * 16.0 + (b * 15.0).round();
            let metres = if y > 0.0 { height } else { 0.0 };
            colors.push([biomes, blend, layer as f32 + 0.25 + tree.shade * 0.5, metres]);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
    (mesh, shadows(trees))
}

/// A flat ellipse at each foot, a little to the right.
fn shadows(trees: &[Standing]) -> Mesh {
    const SIDES: u32 = 14;
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for tree in trees {
        let radius = tree.picture.width * tree.scale * 0.42;
        let center = tree.foot + Vec2::new(0.5, 0.08) * radius;
        let first = positions.len() as u32;
        for i in 0..SIDES {
            let round = Vec2::from_angle(i as f32 / SIDES as f32 * TAU) * Vec2::new(1.0, 0.34);
            let p = center + Vec2::from_angle(6f32.to_radians()).rotate(round) * radius;
            positions.push([p.x, p.y, 0.0]);
        }
        indices.extend((1..SIDES - 1).flat_map(|i| [first, first + i, first + i + 1]));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_street_keeps_the_trees_away() {
        let cells = [GridCell { q: 0, r: 0 }, GridCell { q: 1, r: 0 }];
        let street = StreetData { cells, points: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]], width: 10.0, paved: true };
        assert!(on_street(&street, Vec2::new(25.0, 7.0)));
        assert!(on_street(&street, Vec2::new(44.0, 40.0)));
        assert!(!on_street(&street, Vec2::new(25.0, 8.0)));
        assert!(!on_street(&street, Vec2::new(-8.0, 0.0)));
    }

    #[test]
    fn trees_stand_on_their_foot() {
        let picture = Picture { layer: 2, uv: [0.0, 0.0, 0.5, 0.5], width: 4.0, height: 9.0, foot: 1.0 };
        let foot = Vec2::new(100.0, 50.0);
        let tree = |mirrored| Standing { foot, picture, mirrored, scale: 2.0, shade: 0.5, ground: [1.0 / 3.0, 1.0, 0.0] };
        for (mirrored, left) in [(false, 98.0), (true, 94.0)] {
            let (mesh, _) = into_meshes(&mut [tree(mirrored)]);
            let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            assert_eq!(positions[0], [left, 50.0, 0.0]);
            assert_eq!(positions[2], [left + 8.0, 68.0, -18.0]);
        }
    }
}
