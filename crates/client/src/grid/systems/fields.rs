//! The fields as coloured cells, until the ground itself is drawn as they are.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use hexx::Hex;
use shared::farming::{Plant, Reach};
use shared::grid::{GridCell, GridConfig};

use crate::grid::resources::{Verdict, Verdicts};
use crate::state::resources::{GameDataCache, WorldCache};
use crate::states::AppState;

/// Over the ground and the rivers, under everything that stands on it.
const FIELDS_Z: f32 = -400.0;
/// Over all of it, under the outline of the chosen cells.
const BRUSH_Z: f32 = 0.15;

#[derive(Component)]
pub struct FieldLayer;

#[derive(Component)]
pub struct BrushLayer;

/// The colour of a plant: that of its harvest.
pub fn plant_color(plant: Plant) -> Color {
    match plant {
        Plant::Crop(crop) => Srgba::hex(&crop.params.ripe).unwrap_or(Srgba::WHITE).into(),
        Plant::Orchard(_) => Color::srgb_u8(0x5a, 0x85, 0x48),
    }
}

pub fn verdict_color(verdict: Verdict) -> Color {
    match verdict {
        Verdict::Field(Reach::Near) => Color::srgb_u8(0x4c, 0xa6, 0x4c),
        Verdict::Field(Reach::Far) => Color::srgb_u8(0xe0, 0xb4, 0x2c),
        Verdict::Field(Reach::Remote) => Color::srgb_u8(0xcc, 0x45, 0x30),
        Verdict::Refused(_) => Color::srgb_u8(0x26, 0x28, 0x2a),
        Verdict::Grass => Color::srgb_u8(0xe8, 0xf0, 0xdc),
    }
}

pub fn draw_fields(
    mut commands: Commands,
    mut world: ResMut<WorldCache>,
    game: Res<GameDataCache>,
    grid: Res<GridConfig>,
    old: Query<Entity, With<FieldLayer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    if !world.fields_changed() {
        return;
    }
    world.fields_are_drawn();
    let cells = world.fields().map(|field| {
        let plant = field.crop.and_then(|id| game.farming.plant(id));
        (field.cell, plant.map_or(Color::srgb_u8(0x7f, 0x63, 0x50), plant_color).with_alpha(0.6))
    });
    let layer = Layer::new(&grid, cells.collect(), FIELDS_Z);
    replace(&mut commands, &old, layer, FieldLayer, &mut meshes, &mut materials);
}

pub fn draw_brush(
    mut commands: Commands,
    verdicts: Res<Verdicts>,
    grid: Res<GridConfig>,
    old: Query<Entity, With<BrushLayer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    if !verdicts.is_changed() {
        return;
    }
    let cells = verdicts.0.iter().map(|&(cell, verdict)| (cell, verdict_color(verdict).with_alpha(0.55)));
    let layer = Layer::new(&grid, cells.collect(), BRUSH_Z);
    replace(&mut commands, &old, layer, BrushLayer, &mut meshes, &mut materials);
}

fn replace(
    commands: &mut Commands,
    old: &Query<Entity, impl bevy::ecs::query::QueryFilter>,
    layer: Option<Layer>,
    mark: impl Component,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) {
    for entity in old {
        commands.entity(entity).despawn();
    }
    if let Some(Layer { mesh, at }) = layer {
        let material = ColorMaterial { alpha_mode: AlphaMode2d::Blend, ..default() };
        commands.spawn((
            mark,
            Mesh2d(meshes.add(mesh)),
            MeshMaterial2d(materials.add(material)),
            Transform::from_translation(at),
            DespawnOnExit(AppState::InGame),
        ));
    }
}

struct Layer {
    mesh: Mesh,
    at: Vec3,
}

impl Layer {
    /// Hexagons in one mesh, around the first of them: far from the origin, positions are coarse.
    fn new(grid: &GridConfig, cells: Vec<(GridCell, Color)>, z: f32) -> Option<Self> {
        let center = |cell: &GridCell| grid.layout.hex_to_world_pos(cell.to_hex());
        let origin = center(&cells.first()?.0);
        let middle = grid.layout.hex_to_world_pos(Hex::ZERO);
        let corners = grid.layout.hex_corners(Hex::ZERO).map(|corner| corner - middle);
        let (mut positions, mut colors, mut indices) = (vec![], vec![], vec![]);
        for (cell, color) in &cells {
            let first = positions.len() as u32;
            let at = center(cell) - origin;
            positions.extend(corners.map(|corner| (at + corner).extend(0.0).to_array()));
            colors.extend([color.to_linear().to_f32_array(); 6]);
            indices.extend((1..5).flat_map(|i| [first, first + i, first + i + 1]));
        }
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32(indices));
        Some(Self { mesh, at: origin.extend(z) })
    }
}
