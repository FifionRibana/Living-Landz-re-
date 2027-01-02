//! The cells of the gesture that paints fields, coloured. The fields themselves are drawn by the
//! shader of the ground.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use hexx::Hex;
use shared::farming::{Plant, Reach};
use shared::grid::{GridCell, GridConfig};

use crate::grid::resources::{Verdict, Verdicts};
use crate::states::AppState;

/// Over everything that stands on the ground, under the outline of the chosen cells.
const BRUSH_Z: f32 = 0.15;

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
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if let Some(Layer { mesh, at }) = Layer::new(&grid, cells.collect(), BRUSH_Z) {
        commands.spawn((
            BrushLayer,
            Mesh2d(meshes.add(mesh)),
            MeshMaterial2d(materials.add(Layer::material())),
            Transform::from_translation(at),
            DespawnOnExit(AppState::InGame),
        ));
    }
}

/// Cells in colour, over the ground.
pub struct Layer {
    pub mesh: Mesh,
    pub at: Vec3,
}

impl Layer {
    /// Hexagons in one mesh, around the first of them: far from the origin, positions are coarse.
    pub fn new(grid: &GridConfig, cells: Vec<(GridCell, Color)>, z: f32) -> Option<Self> {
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

    pub fn material() -> ColorMaterial {
        ColorMaterial { alpha_mode: AlphaMode2d::Blend, ..default() }
    }
}
