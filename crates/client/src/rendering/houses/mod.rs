//! Houses and buildings folded from an atlas of flat pieces, see docs/maisons/regles.md and
//! docs/batiments/regles.md. They are not entities: one mesh holds all those of a chunk,
//! another their shadows, others the yards, the smokes and the sails that turn.

mod atlas;
mod fold;
mod layout;
mod material;
mod pieces;
#[cfg(any(test, feature = "showcase"))]
mod samples;
#[cfg(feature = "showcase")]
pub mod buildings_showcase;
#[cfg(feature = "showcase")]
pub mod showcase;

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use hexx::{Hex, HexLayout};
use shared::constants::CHUNK_SIZE;
use shared::grid::{GridCell, GridConfig};
use shared::{BuildingTypeEnum, Stage, StreetData, TerrainChunkId};

use crate::camera::MainCamera;
use crate::networking::client::game_client::world_name;
use crate::rendering::cliff::is_steep;
use crate::rendering::terrain::systems::biome_at;
use crate::rendering::weather::Weather;
use crate::state::resources::WorldCache;
use crate::states::AppState;
use crate::ui::screens::facts::now;
use crate::ui::debug::layer_state::{DebugLayer, DebugLayerVisibility};
use atlas::HouseAtlas;
use fold::{Fold, House, shadows};
use layout::{Look, Street};
use shared::land::{Place, Rect};
use shared::ground::{in_water, to_ground, to_world};
use material::{HouseMaterial, SmokeMaterial, YardMaterial};
use pieces::{Laid, smokes_mesh, yards_mesh};
pub use material::ShadowMaterial;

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
            Material2dPlugin::<YardMaterial>::default(),
            Material2dPlugin::<SmokeMaterial>::default(),
        ))
        .init_resource::<BuiltGround>()
        .add_systems(Startup, atlas::load)
        .add_systems(
            Update,
            (
                atlas::join,
                build_chunks.run_if(resource_exists::<HouseAtlas>),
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

/// Something built on a cell. Without a place, a dwelling: its houses find theirs.
#[derive(Clone, PartialEq)]
struct Built {
    cell: GridCell,
    id: u64,
    kind: BuildingTypeEnum,
    place: Option<Place>,
    /// What stands of it: a site puts up its pieces one after the other.
    stages: Vec<Stage>,
}

impl Built {
    /// The ground of a building, from the centre of its cell.
    fn land(&self) -> Option<(Hex, Rect)> {
        self.place.map(|place| (self.cell.to_hex(), place.kept(self.kind)))
    }
}

/// The houses and the buildings of a chunk. Their shadows, the yards, the smokes
/// and the sails that turn are its children.
#[derive(Component)]
pub struct HouseChunk {
    id: TerrainChunkId,
    built: Vec<Built>,
    /// What stands past the edge of the chunk and makes its houses give way.
    around: Vec<Built>,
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

type Materials = (Handle<HouseMaterial>, Handle<ShadowMaterial>, Handle<YardMaterial>, Handle<SmokeMaterial>);

/// Folds again the chunks where something was built or removed, or whose streets changed.
#[allow(clippy::too_many_arguments)]
pub fn build_chunks(
    mut commands: Commands,
    mut cache: Option<ResMut<WorldCache>>,
    atlas: Res<HouseAtlas>,
    grid: Res<GridConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut house_materials: ResMut<Assets<HouseMaterial>>,
    mut shadow_materials: ResMut<Assets<ShadowMaterial>>,
    mut yard_materials: ResMut<Assets<YardMaterial>>,
    mut smoke_materials: ResMut<Assets<SmokeMaterial>>,
    mut ground: ResMut<BuiltGround>,
    weather: Res<Weather>,
    mut snowed: Local<bool>,
    mut last_look: Local<u64>,
    chunks: Query<(Entity, &HouseChunk)>,
    mut materials: Local<Option<Materials>>,
) {
    let Some(cache) = cache.as_mut().map(|c| c.bypass_change_detection()) else { return };
    let snow = weather.snows();
    if *snowed != snow {
        *snowed = snow;
        cache.mark_buildings_dirty();
    }
    // Once a second, the sites may have grown.
    let now = now();
    if *last_look != now {
        *last_look = now;
        if cache.loaded_buildings().any(|building| building.site().is_some()) {
            cache.mark_buildings_dirty();
        }
    }
    if !cache.is_buildings_dirty() {
        return;
    }

    let mut wanted: HashMap<TerrainChunkId, Vec<Built>> = HashMap::new();
    let mut lands: HashMap<GridCell, (TerrainChunkId, Built)> = HashMap::new();
    for building in cache.loaded_buildings() {
        let base = &building.base_data;
        let Some(kind) = building.to_building_type() else { continue };
        let stages = building.stages(now);
        let built = Built { cell: base.cell, id: base.id, kind, place: base.place, stages };
        if built.place.is_some() {
            lands.insert(built.cell, (base.chunk, built.clone()));
        }
        if built.place.is_some() || level(base.building_type_id).is_some() {
            wanted.entry(base.chunk).or_default().push(built);
        }
    }
    for built in wanted.values_mut() {
        built.sort_unstable_by_key(|b| (b.cell.q, b.cell.r));
    }
    let around = |id: &TerrainChunkId, built: &[Built]| {
        let dwellings = built.iter().filter(|b| b.place.is_none());
        let near = dwellings.flat_map(|b| b.cell.neighbors()).filter_map(|cell| lands.get(&cell));
        let mut near: Vec<Built> = near.filter(|(chunk, _)| chunk != id).map(|(_, b)| Built { stages: vec![], ..b.clone() }).collect();
        near.sort_unstable_by_key(|b| (b.cell.q, b.cell.r));
        near.dedup();
        near
    };

    let mut changed: HashSet<TerrainChunkId> = HashSet::new();
    for (entity, chunk) in &chunks {
        if wanted.get(&chunk.id).is_some_and(|built| *built == chunk.built && around(&chunk.id, built) == chunk.around)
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

    let (house_material, shadow_material, yard_material, smoke_material) = materials
        .get_or_insert_with(|| {
            (
                house_materials.add(HouseMaterial::new(atlas.0.clone())),
                shadow_materials.add(ShadowMaterial::default()),
                yard_materials.add(YardMaterial::default()),
                smoke_materials.add(SmokeMaterial::default()),
            )
        })
        .clone();
    // A chunk comes with its buildings: without its terrain, it is on its way out.
    wanted.retain(|id, _| cache.get_terrain(&world_name(), id).is_some());
    let left = wanted.len().saturating_sub(PER_FRAME);
    for (id, here) in wanted.into_iter().take(PER_FRAME) {
        let Some(terrain) = cache.get_terrain(&world_name(), &id) else { continue };
        let started = std::time::Instant::now();
        let streets = cache.streets_for_chunk(&id).to_vec();
        let origin = Vec2::new(id.x as f32, id.y as f32) * CHUNK_SIZE;
        let steep = |p| cache.get_terrain_global().is_some_and(|map| is_steep(map, p));
        let around = around(&id, &here);
        let lands: Vec<_> = here.iter().chain(&around).filter_map(Built::land).collect();
        let (mut houses, mut built) = chunk_houses(&grid.layout, origin, &here, &streets, &lands, |p| {
            !in_water(&terrain.sdf_data, &id, p) && !steep(p)
        });

        for house in &mut houses {
            house.snow = snow;
            house.ground = biome_at(cache, origin + to_world(house.center));
        }
        let mut fold = Fold::new(snow);
        houses.iter().for_each(|house| fold.house(house));
        let mut laid = Laid::default();
        for Built { cell, id: building, kind, place, stages } in &here {
            let Some(place) = place else { continue };
            let center = grid.layout.hex_to_world_pos(cell.to_hex());
            let mut land = place.land();
            land.origin += to_ground(center - origin);
            let ground = biome_at(cache, origin + to_world(land.origin));
            fold.building(stages, land, ground, *building as i64, &mut laid);
            built.push((center, place.kept(*kind)));
        }
        let triangles = fold.triangles();
        for (entity, chunk) in &chunks {
            if chunk.id == id {
                commands.entity(entity).despawn();
            }
        }
        let shadow = shadows(houses.iter().map(House::shadow).chain(laid.shadows));
        let mut chunk = commands.spawn((
            Name::new(format!("Houses_{}_{}", id.x, id.y)),
            HouseChunk { id, built: here, around, streets, snow },
            Mesh2d(meshes.add(fold.into_mesh())),
            MeshMaterial2d(house_material.clone()),
            Transform::from_translation(origin.extend(-200.0)),
        ));
        // Drawn before the other see-through things that stand on the ground.
        chunk.with_child((
            Mesh2d(meshes.add(shadow)),
            MeshMaterial2d(shadow_material.clone()),
            Transform::from_xyz(0.0, 0.0, -100.0),
        ));
        if !laid.yards.is_empty() {
            // Under all the shadows, over the rivers and the cliffs.
            chunk.with_child((
                Mesh2d(meshes.add(yards_mesh(laid.yards))),
                MeshMaterial2d(yard_material.clone()),
                Transform::from_xyz(0.0, 0.0, -150.0),
            ));
        }
        if !laid.sails.is_empty() {
            chunk.with_child((Mesh2d(meshes.add(laid.sails.into_mesh())), MeshMaterial2d(house_material.clone())));
        }
        if !laid.smokes.is_empty() {
            // Over the houses and the trees.
            chunk.with_child((
                Mesh2d(meshes.add(smokes_mesh(&laid.smokes))),
                MeshMaterial2d(smoke_material.clone()),
                Transform::from_xyz(0.0, 0.0, 10.0),
            ));
        }
        if ground.0.get(&id) != Some(&built) {
            ground.0.insert(id, built);
            changed.insert(id);
        }
        info!(
            "Houses of chunk ({},{}): {} houses, {} buildings, {triangles} triangles in {:.1} ms",
            id.x,
            id.y,
            houses.len(),
            lands.len(),
            started.elapsed().as_secs_f32() * 1000.0
        );
    }
    if left == 0 {
        cache.clear_buildings_dirty();
    }

    // The trees around make room, or come back.
    for id in changed {
        for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
            cache.change_ground(TerrainChunkId { x: id.x + dx, y: id.y + dy });
        }
    }
}

/// The houses of the dwellings of a chunk, from its `origin`, and the ground they take, with
/// the centre of their cell in the world. `buildable` is asked about points of the world.
fn chunk_houses(
    layout: &HexLayout,
    origin: Vec2,
    built_here: &[Built],
    streets: &[StreetData],
    lands: &[(Hex, Rect)],
    buildable: impl Fn(Vec2) -> bool,
) -> (Vec<House>, Vec<(Vec2, Rect)>) {
    let streets: Vec<Street> = streets.iter().map(|street| Street::new(layout, street)).collect();
    let (mut houses, mut built) = (Vec::new(), Vec::new());
    for Built { cell, id, kind, .. } in built_here {
        let Some(level) = level(kind.to_id()) else { continue };
        let center = layout.hex_to_world_pos(cell.to_hex());
        let offset = to_ground(center - origin);
        for house in layout::houses(layout, &streets, lands, cell.to_hex(), level, Look::of(*id, level), |plot| {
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
    mut yards: ResMut<Assets<YardMaterial>>,
    mut smokes: ResMut<Assets<SmokeMaterial>>,
    mut chunks: Query<&mut Visibility, With<HouseChunk>>,
) {
    let Ok(Projection::Orthographic(view)) = camera.single() else { return };
    let shown = shown(view.scale);
    if houses.iter().any(|(_, material)| material.params.shown != shown) {
        houses.iter_mut().for_each(|(_, material)| material.params.shown = shown);
        shadows.iter_mut().for_each(|(_, material)| material.color.alpha = ShadowMaterial::ALPHA * shown);
        yards.iter_mut().for_each(|(_, material)| material.params.shown = shown);
        smokes.iter_mut().for_each(|(_, material)| material.params.shown = shown);
    }
    let visible = shown > 0.0 && layers.is_visible(DebugLayer::Buildings);
    let wanted = if visible { Visibility::Inherited } else { Visibility::Hidden };
    for mut visibility in &mut chunks {
        visibility.set_if_neq(wanted);
    }
}

/// 1 near, 0 from far away. `scale`: world units per pixel.
pub fn shown(scale: f32) -> f32 {
    1.0 - smoothstep(FADE[0], FADE[1], scale)
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::level;

    #[test]
    fn dwellings_have_twelve_levels() {
        let levels: Vec<_> = (1300..1360).filter_map(level).collect();
        assert_eq!(levels, (1..=12).collect::<Vec<_>>());
        assert_eq!(level(1310), Some(1));
        assert_eq!(level(1342), Some(12));
    }
}
