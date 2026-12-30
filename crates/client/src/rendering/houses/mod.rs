//! Houses folded from an atlas of flat pieces, see docs/maisons/regles.md. They are not
//! entities: one mesh holds all those of a chunk, another their shadows.

mod atlas;
mod fold;
mod layout;
mod material;
#[cfg(any(test, feature = "showcase"))]
mod samples;
#[cfg(feature = "showcase")]
pub mod showcase;

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use hexx::HexLayout;
use shared::constants::CHUNK_SIZE;
use shared::grid::{GridCell, GridConfig};
use shared::{StreetData, TerrainChunkId};

use crate::camera::MainCamera;
use crate::networking::client::game_client::world_name;
use crate::rendering::cliff::is_steep;
use crate::rendering::terrain::components::TreeChunkMesh;
use crate::rendering::terrain::systems::{biome_at, in_water, spawn_trees};
use crate::rendering::weather::Weather;
use crate::state::resources::WorldCache;
use crate::states::AppState;
use crate::ui::debug::layer_state::{DebugLayer, DebugLayerVisibility};
use atlas::HouseAtlas;
use fold::{Fold, House, shadows};
use layout::{Look, Rect, Street, to_ground, to_world};
use material::{HouseMaterial, ShadowMaterial};

/// Chunks built in one frame, at most: a full one takes about 10 ms.
const PER_FRAME: usize = 1;
/// World units per pixel from which the houses begin to fade, then are gone.
const FADE: [f32; 2] = [8.0, 12.0];
/// A tree standing past the edge of its chunk, in world units.
const TREE_REACH: f32 = 60.0;

pub struct HousesPlugin;

impl Plugin for HousesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<HouseMaterial>::default(),
            Material2dPlugin::<ShadowMaterial>::default(),
        ))
        .init_resource::<BuiltGround>()
        .add_systems(Startup, atlas::load)
        .add_systems(
            Update,
            (
                atlas::join,
                build_chunks.run_if(resource_exists::<HouseAtlas>).before(spawn_trees),
                fade.after(build_chunks),
            )
                .run_if(in_state(AppState::InGame)),
        );
    }
}

/// Level of a dwelling, from 1 to 12, or nothing for the other buildings.
pub fn level(building_type_id: i16) -> Option<usize> {
    let (tier, step) = ((building_type_id - 1310) / 10, (building_type_id - 1310) % 10);
    (building_type_id >= 1310 && tier < 4 && step < 3).then(|| (tier * 3 + step + 1) as usize)
}

/// A dwelling: cell, building, type.
type Dwelling = (GridCell, u64, i16);

/// The houses of a chunk. Its shadows are its child.
#[derive(Component)]
pub struct HouseChunk {
    id: TerrainChunkId,
    dwellings: Vec<Dwelling>,
    streets: Vec<StreetData>,
    snow: bool,
}

/// The ground under the houses, by chunk: no tree grows there.
#[derive(Resource, Default)]
pub struct BuiltGround(HashMap<TerrainChunkId, Vec<(Vec2, Rect)>>);

impl BuiltGround {
    /// Whether a point of the world is in a house, or just against it.
    pub fn contains(&self, p: Vec2) -> bool {
        let at = |p: Vec2| {
            let id = (p / CHUNK_SIZE).floor().as_ivec2();
            TerrainChunkId { x: id.x, y: id.y }
        };
        // A house may stand past the edge of its chunk.
        let near = Vec2::splat(TREE_REACH);
        let mut chunks = vec![at(p - near), at(p + near), at(p + near * Vec2::new(1.0, -1.0)), at(p + near * Vec2::new(-1.0, 1.0))];
        chunks.dedup();
        chunks.iter().filter_map(|id| self.0.get(id)).flatten().any(|(cell, rect)| {
            let from_cell = p - *cell;
            from_cell.length_squared() < 100.0 * 100.0 && rect.contains(to_ground(from_cell), 1.0)
        })
    }
}

/// Rebuilds the houses of the chunks whose dwellings or streets changed.
#[allow(clippy::too_many_arguments)]
fn build_chunks(
    mut commands: Commands,
    mut cache: Option<ResMut<WorldCache>>,
    atlas: Res<HouseAtlas>,
    grid: Res<GridConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut house_materials: ResMut<Assets<HouseMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
    mut ground: ResMut<BuiltGround>,
    weather: Res<Weather>,
    mut snowed: Local<bool>,
    chunks: Query<(Entity, &HouseChunk)>,
    trees: Query<(Entity, &TreeChunkMesh)>,
    mut materials: Local<Option<(Handle<HouseMaterial>, Handle<ShadowMaterial>)>>,
) {
    let Some(cache) = cache.as_mut().map(|c| c.bypass_change_detection()) else { return };
    let snow = weather.snows();
    if *snowed != snow {
        *snowed = snow;
        cache.mark_buildings_dirty();
    }
    if !cache.is_buildings_dirty() {
        return;
    }

    let mut wanted: HashMap<TerrainChunkId, Vec<Dwelling>> = HashMap::new();
    for building in cache.loaded_buildings() {
        let base = &building.base_data;
        if level(base.building_type_id).is_some() {
            wanted.entry(base.chunk).or_default().push((base.cell, base.id, base.building_type_id));
        }
    }
    for dwellings in wanted.values_mut() {
        dwellings.sort_unstable_by_key(|(cell, ..)| (cell.q, cell.r));
    }

    let mut changed: HashSet<TerrainChunkId> = HashSet::new();
    for (entity, chunk) in &chunks {
        if wanted.get(&chunk.id) == Some(&chunk.dwellings)
            && cache.streets_for_chunk(&chunk.id) == chunk.streets
            && chunk.snow == snow
        {
            wanted.remove(&chunk.id);
        } else if !wanted.contains_key(&chunk.id) {
            commands.entity(entity).despawn();
            ground.0.remove(&chunk.id);
            changed.insert(chunk.id);
        }
    }

    let (house_material, shadow_material) = materials
        .get_or_insert_with(|| {
            (
                house_materials.add(HouseMaterial::new(atlas.0.clone())),
                shadow_materials.add(ShadowMaterial::default()),
            )
        })
        .clone();
    // A chunk comes with its buildings: without its terrain, it is on its way out.
    wanted.retain(|id, _| cache.get_terrain(&world_name(), id).is_some());
    let left = wanted.len().saturating_sub(PER_FRAME);
    for (id, dwellings) in wanted.into_iter().take(PER_FRAME) {
        let Some(terrain) = cache.get_terrain(&world_name(), &id) else { continue };
        let started = std::time::Instant::now();
        let streets = cache.streets_for_chunk(&id).to_vec();
        let origin = Vec2::new(id.x as f32, id.y as f32) * CHUNK_SIZE;
        let steep = |p| cache.get_terrain_global().is_some_and(|map| is_steep(map, p));
        let (mut houses, built) = chunk_houses(&grid.layout, origin, &dwellings, &streets, |p| !in_water(terrain, p) && !steep(p));

        for house in &mut houses {
            house.snow = snow;
            house.ground = biome_at(cache, origin + to_world(house.center));
        }
        let mut fold = Fold::default();
        houses.iter().for_each(|house| fold.house(house));
        let triangles = fold.triangles();
        for (entity, chunk) in &chunks {
            if chunk.id == id {
                commands.entity(entity).despawn();
            }
        }
        let shadow = shadows(&houses);
        commands
            .spawn((
                Name::new(format!("Houses_{}_{}", id.x, id.y)),
                HouseChunk { id, dwellings, streets, snow },
                Mesh2d(meshes.add(fold.into_mesh())),
                MeshMaterial2d(house_material.clone()),
                // Under the pictures of the buildings, which are drawn after and look at the depth.
                Transform::from_translation(origin.extend(-200.0)),
            ))
            // Drawn before the other see-through things that stand on the ground.
            .with_child((
                Mesh2d(meshes.add(shadow)),
                MeshMaterial2d(shadow_material.clone()),
                Transform::from_xyz(0.0, 0.0, -100.0),
            ));
        if ground.0.get(&id) != Some(&built) {
            ground.0.insert(id, built);
            changed.insert(id);
        }
        info!(
            "Houses of chunk ({},{}): {} houses, {triangles} triangles in {:.1} ms",
            id.x,
            id.y,
            houses.len(),
            started.elapsed().as_secs_f32() * 1000.0
        );
    }
    if left == 0 {
        cache.clear_buildings_dirty();
    }

    // The trees around make room, or come back.
    for (entity, tree) in &trees {
        if changed.iter().any(|id| (id.x - tree.chunk_id.x).abs() <= 1 && (id.y - tree.chunk_id.y).abs() <= 1) {
            commands.entity(entity).despawn();
        }
    }
}

/// The houses of the dwellings of a chunk, from its `origin`, and the ground they take, with
/// the centre of their cell in the world. `buildable` is asked about points of the world.
fn chunk_houses(
    layout: &HexLayout,
    origin: Vec2,
    dwellings: &[Dwelling],
    streets: &[StreetData],
    buildable: impl Fn(Vec2) -> bool,
) -> (Vec<House>, Vec<(Vec2, Rect)>) {
    let streets: Vec<Street> = streets.iter().map(|street| Street::new(layout, street)).collect();
    let (mut houses, mut built) = (Vec::new(), Vec::new());
    for (cell, id, building_type) in dwellings {
        let Some(level) = level(*building_type) else { continue };
        let center = layout.hex_to_world_pos(cell.to_hex());
        let offset = to_ground(center - origin);
        for house in layout::houses(layout, &streets, cell.to_hex(), level, Look::of(*id, level), |plot| {
            plot.corners(0.0).iter().all(|p| buildable(center + to_world(*p)))
        }) {
            built.push((center, house.foot()));
            houses.push(House { center: house.center + offset, ..house });
        }
    }
    (houses, built)
}

/// Fades the houses from far away, then hides them. Also follows the "buildings" box of the
/// debug panel.
fn fade(
    layers: Res<DebugLayerVisibility>,
    camera: Query<&Projection, With<MainCamera>>,
    mut houses: ResMut<Assets<HouseMaterial>>,
    mut shadows: ResMut<Assets<ShadowMaterial>>,
    mut chunks: Query<&mut Visibility, With<HouseChunk>>,
) {
    let Ok(Projection::Orthographic(view)) = camera.single() else { return };
    let shown = 1.0 - smoothstep(FADE[0], FADE[1], view.scale);
    if houses.iter().any(|(_, material)| material.params.shown != shown) {
        houses.iter_mut().for_each(|(_, material)| material.params.shown = shown);
        shadows.iter_mut().for_each(|(_, material)| material.color.alpha = ShadowMaterial::ALPHA * shown);
    }
    let visible = shown > 0.0 && layers.is_visible(DebugLayer::Buildings);
    let wanted = if visible { Visibility::Inherited } else { Visibility::Hidden };
    for mut visibility in &mut chunks {
        visibility.set_if_neq(wanted);
    }
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1, the same on every machine: the sequence of a library generator
/// may change from one version to the next.
fn chance(keys: &[i64]) -> f32 {
    let mut h: u64 = 0xcbf29ce484222325;
    for key in keys {
        h ^= *key as u64;
        h = h.wrapping_mul(0x100000001b3);
        h ^= h >> 32;
    }
    h = h.wrapping_mul(0x9E3779B97F4A7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    (((h ^ (h >> 32)) & 0xffff_ffff) as f64 / 4294967296.0) as f32
}

#[cfg(test)]
mod tests {
    use super::{chance, level};

    #[test]
    fn dwellings_have_twelve_levels() {
        let levels: Vec<_> = (1300..1360).filter_map(level).collect();
        assert_eq!(levels, (1..=12).collect::<Vec<_>>());
        assert_eq!(level(1310), Some(1));
        assert_eq!(level(1342), Some(12));
    }

    #[test]
    fn chance_matches_the_reference() {
        // alea(...) in docs/maisons/reference/rangement.py
        for (keys, expected) in CASES {
            assert!((chance(keys) - expected).abs() < 1e-6, "{keys:?}");
        }
    }

    const CASES: [(&[i64], f32); 5] = [
        (&[0], 0.49815323),
        (&[7], 0.70805968),
        (&[-3, 5, 20], 0.94283448),
        (&[123456789, -1, 9], 0.05365146),
        (&[1099511627776, 0, 3, 1], 0.84152028),
    ];
}
