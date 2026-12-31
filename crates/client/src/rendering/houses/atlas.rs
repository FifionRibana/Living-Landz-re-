//! The atlas: where each piece is, and its five pictures joined in one texture. Each size
//! is painted for itself, so the smaller ones can't be computed from the largest.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use serde::Deserialize;

/// From the finest to the coarsest, in pixels per metre.
const LEVELS: [u32; 5] = [16, 8, 4, 2, 1];

#[derive(Deserialize)]
struct Cell {
    x: f32,
    y: f32,
    #[serde(rename = "l_m")]
    width: f32,
    #[serde(rename = "h_m")]
    height: f32,
}

#[derive(Deserialize)]
struct Pieces {
    #[serde(rename = "px_par_metre")]
    pixels_per_metre: f32,
    #[serde(rename = "taille")]
    size: [f32; 2],
    #[serde(rename = "cellules")]
    cells: HashMap<String, Cell>,
}

static PIECES: LazyLock<Pieces> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../../assets/sprites/houses/atlas.json"))
        .expect("assets/sprites/houses/atlas.json is not valid")
});

fn cell(name: &str) -> &'static Cell {
    PIECES.cells.get(name).unwrap_or_else(|| panic!("no piece {name} in the house atlas"))
}

pub fn has(name: &str) -> bool {
    PIECES.cells.contains_key(name)
}

/// Width and height of a piece, in metres.
pub fn size(name: &str) -> (f32, f32) {
    let cell = cell(name);
    (cell.width, cell.height)
}

/// Texture coordinate of a point of a piece, in metres from its bottom left corner.
pub fn uv(name: &str, a: f32, b: f32) -> [f32; 2] {
    let cell = cell(name);
    let scale = PIECES.pixels_per_metre;
    [
        (cell.x + a * scale) / PIECES.size[0],
        (cell.y + (cell.height - b) * scale) / PIECES.size[1],
    ]
}

/// The five pictures, until they are all there.
#[derive(Resource)]
pub struct HouseAtlasLevels([Handle<Image>; 5]);

/// The finished texture.
#[derive(Resource)]
pub struct HouseAtlas(pub Handle<Image>);

/// Stops here when a building needs a piece that is not in the atlas.
pub fn load(mut commands: Commands, assets: Res<AssetServer>) {
    if let Err(e) = super::pieces::check() {
        panic!("assets/data/batiments.json: {e}");
    }
    commands.insert_resource(HouseAtlasLevels(
        LEVELS.map(|n| assets.load(format!("sprites/houses/atlas_{n}.png"))),
    ));
}

pub fn join(
    mut commands: Commands,
    levels: Option<Res<HouseAtlasLevels>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(levels) = levels else { return };
    let pictures: Vec<&Image> = levels.0.iter().filter_map(|h| images.get(h)).collect();
    if pictures.len() < LEVELS.len() {
        return;
    }
    let atlas = with_mipmaps(&pictures);
    commands.insert_resource(HouseAtlas(images.add(atlas)));
    commands.remove_resource::<HouseAtlasLevels>();
}

fn with_mipmaps(levels: &[&Image]) -> Image {
    let full = levels[0].width();
    let mut data = Vec::new();
    for (i, level) in levels.iter().enumerate() {
        assert_eq!(level.width(), full >> i, "wrong size for level {i} of the house atlas");
        assert_eq!(level.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
        data.extend_from_slice(level.data.as_ref().expect("house atlas level without pixels"));
    }
    let mut atlas = Image::new_uninit(
        Extent3d { width: full, height: levels[0].height(), depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    atlas.data = Some(data);
    atlas.texture_descriptor.mip_level_count = levels.len() as u32;
    atlas.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        // A wall seen from the side is squeezed in one direction only.
        anisotropy_clamp: 4,
        ..default()
    });
    atlas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_each_other_in_one_texture() {
        let level = |size: u32| {
            Image::new_fill(
                Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                TextureDimension::D2,
                &[size as u8; 4],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            )
        };
        let levels = [level(4), level(2), level(1)];
        let atlas = with_mipmaps(&levels.iter().collect::<Vec<_>>());
        let data = atlas.data.unwrap();
        assert_eq!(atlas.texture_descriptor.mip_level_count, 3);
        assert_eq!(data.len(), (16 + 4 + 1) * 4);
        assert_eq!((data[0], data[64], data[80]), (4, 2, 1));
    }

    #[test]
    fn pieces_stay_inside_the_atlas() {
        assert_eq!(PIECES.cells.len(), 242);
        for (name, cell) in &PIECES.cells {
            for [u, v] in [uv(name, 0.0, 0.0), uv(name, cell.width, cell.height)] {
                assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v), "{name}");
            }
        }
    }
}
