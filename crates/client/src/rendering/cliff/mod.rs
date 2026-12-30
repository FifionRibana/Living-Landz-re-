//! Cliffs: finds their lips in the heights of the map (see [`lips`]) and draws each one on
//! a ribbon, as the rivers are. No-op for maps without a metric scale (Azgaar).

mod lips;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use shared::TerrainGlobalData;

use crate::rendering::river::ribbon::{RibbonTile, strip};
use crate::rendering::river::{ART_METRES_PER_UNIT, TILE_SIZE, into_mesh};
use crate::state::resources::WorldCache;
use crate::states::AppState;
use lips::{FALL, Heights, STEEP_DEG};

/// In front of the rivers (−600), behind the sea (−500).
const CLIFF_Z: f32 = -599.0;
/// Ground covered above the lip and past the foot, in drawing metres.
const ABOVE_M: f32 = 4.0;
const BELOW_M: f32 = 10.0;
/// A wall seen from the side or from behind keeps this much, or it is only a scratch.
const SIDE_VIEW: f32 = 0.25;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct CliffMaterial {
    /// See `ART_METRES_PER_UNIT`.
    #[uniform(0)]
    metres_per_unit: f32,
}

impl Material2d for CliffMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/cliff.wgsl".into()
    }
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Component)]
struct CliffEntity;

pub struct CliffPlugin;

impl Plugin for CliffPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<CliffMaterial>::default())
            .add_systems(Update, spawn_cliffs.run_if(in_state(AppState::InGame)));
    }
}

/// Builds the cliffs once per map.
fn spawn_cliffs(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CliffMaterial>>,
    world_cache: Option<Res<WorldCache>>,
    existing: Query<Entity, With<CliffEntity>>,
    mut loaded_for: Local<Option<String>>,
) {
    let Some(terrain) = world_cache.as_ref().and_then(|c| c.get_terrain_global()) else {
        return;
    };
    if loaded_for.as_deref() == Some(terrain.name.as_str()) {
        return;
    }
    *loaded_for = Some(terrain.name.clone());
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let started = std::time::Instant::now();
    let tiles = build_tiles(terrain);
    let material = materials.add(CliffMaterial { metres_per_unit: ART_METRES_PER_UNIT });
    let (tile_count, mut vertex_count) = (tiles.len(), 0);
    for tile in tiles.into_values() {
        vertex_count += tile.positions.len();
        commands.spawn((
            CliffEntity,
            Name::new("Cliffs"),
            Mesh2d(meshes.add(into_mesh(tile))),
            MeshMaterial2d(material.clone()),
            Transform::from_xyz(0.0, 0.0, CLIFF_Z),
        ));
    }
    info!("Cliffs: {vertex_count} vertices in {tile_count} tiles, {:?}", started.elapsed());
}

fn build_tiles(terrain: &TerrainGlobalData) -> HashMap<IVec2, RibbonTile> {
    let mut tiles = HashMap::default();
    let at = |i: usize| height_at(terrain, i);
    let Some(heights) = heights(terrain, &at) else {
        return tiles;
    };
    let (width, height) = (heights.width, heights.height);
    let rocks = read_rocks(&terrain.name);

    for lip in heights.lips() {
        let line: Vec<Vec2> = lip.points.iter().map(|p| terrain.cell_to_world(&p.to_array())).collect();
        let rock = rocks.as_ref().map_or(0, |rocks| {
            let p = lip.points[lip.points.len() / 2] / Vec2::new(width as f32, height as f32);
            // Row 0 is the south, as everywhere in a Ymir map.
            rocks.get_pixel((p.x * rocks.width() as f32) as u32, (p.y * rocks.height() as f32) as u32).0[0]
        });
        // No scree when the foot is in the sea.
        let scree = if lip.height > FALL { 1.0 } else { 0.0 };

        let grown = growth(&line, &lip.points, &heights, lip.height);

        let along = |i: usize| line[(i + 1).min(line.len() - 1)] - line[i.saturating_sub(1)];
        // One ribbon for each stretch of wall.
        for run in (0..line.len()).collect::<Vec<_>>().chunk_by(|a, b| grown[*a].max(grown[*b]) > 0.0) {
            let first = run[0];
            if run.len() < 3 {
                continue;
            }
            strip(&line[first..first + run.len()], ART_METRES_PER_UNIT, TILE_SIZE, &mut tiles, |i, _| {
                // Downhill is on the right: this is 1 when it points to the bottom of the screen.
                let facing = along(first + i).normalize_or_zero().x.max(SIDE_VIEW);
                let fall = FALL * ART_METRES_PER_UNIT * grown[first + i];
                ([fall + BELOW_M, ABOVE_M], [fall, facing, scree, rock as f32])
            });
        }
    }
    tiles
}

fn height_at(terrain: &TerrainGlobalData, i: usize) -> f32 {
    let code = u16::from_le_bytes([terrain.heightmap_values[2 * i], terrain.heightmap_values[2 * i + 1]]);
    terrain.height_min_m + code as f32 * terrain.metres_per_height_unit
}

/// None for a map without a metric scale.
fn heights<'a>(terrain: &TerrainGlobalData, at: &'a dyn Fn(usize) -> f32) -> Option<Heights<'a>> {
    let (width, height) = (terrain.heightmap_width as usize, terrain.heightmap_height as usize);
    let is_metric = terrain.metres_per_height_unit > 0.0 && terrain.heightmap_values.len() == width * height * 2;
    is_metric.then_some(Heights { width, height, cell: terrain.metres_per_cell, at })
}

/// Whether the ground is as steep as a cliff at a point of the world.
pub fn is_steep(terrain: &TerrainGlobalData, pos: Vec2) -> bool {
    let at = |i: usize| height_at(terrain, i);
    heights(terrain, &at).is_some_and(|heights| {
        let size = Vec2::new(heights.width as f32, heights.height as f32);
        let p = pos / Vec2::new(terrain.world_width, terrain.world_height) * size - 0.5;
        let p = p.clamp(Vec2::ZERO, size - 2.0).as_uvec2();
        heights.slope(p.x as usize, p.y as usize) > STEEP_DEG.to_radians().tan()
    })
}

/// Share of the full height at each point of a lip. The wall comes and goes along the way,
/// more often there as the slope gets steeper, and is 0 at both ends of the lip.
fn growth(line: &[Vec2], cells: &[Vec2], heights: &Heights, level: f32) -> Vec<f32> {
    let slopes: Vec<f32> = cells
        .iter()
        .map(|p| heights.slope(p.x as usize, p.y as usize).atan().to_degrees())
        .collect();
    let mut s = 0.0;
    (0..line.len())
        .map(|i| {
            s += line[i].distance(line[i.saturating_sub(1)]);
            let around = &slopes[i.saturating_sub(6)..(i + 7).min(slopes.len())];
            let slope = around.iter().sum::<f32>() / around.len() as f32;
            let wave = 0.5 + 0.3 * (s / 95.0 + level).sin() + 0.2 * (s / 41.0 + level * 2.3).sin();
            let from_end = i.min(line.len() - 1 - i) as f32 / 4.0;
            ((wave + (slope - STEEP_DEG) / 12.0 - 0.5) / 0.35).clamp(0.0, 1.0).min(from_end)
        })
        .collect()
}

/// Kind of rock at the surface, one `ymir.RockClass` per pixel.
fn read_rocks(map_name: &str) -> Option<image::GrayImage> {
    let rel = format!("assets/maps/{map_name}.ymir/geologie_roches.png");
    ["../../", ""]
        .iter()
        .find_map(|base| image::open(format!("{base}{rel}")).ok())
        .map(|image| image.into_luma8())
}
