//! The atlas of the trees, painted by docs/arbres/reference/atlas.py: where each picture is,
//! and its four files joined in one texture of four layers.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::ComputeTaskPool;
use serde::Deserialize;
use shared::TreeAge;

/// The evergreens that never change, then the others as they are in one season.
const SERIES: [&str; 2] = ["always", "summer"];
const LAYERS_PER_SERIES: usize = 2;
pub const VARIANTS: usize = 4;
/// Down to an eighth of the size: the pictures are only 8 pixels apart.
const LEVELS: u32 = 4;

/// A picture stands on its bottom edge. Lengths in metres.
#[derive(Clone, Copy, Debug, Default)]
pub struct Picture {
    pub layer: usize,
    /// Left, top, right, bottom.
    pub uv: [f32; 4],
    pub width: f32,
    pub height: f32,
    /// From the left edge to the middle of the trunk.
    pub foot: f32,
}

/// By age, then variant.
pub type Pictures = [[Picture; VARIANTS]; 6];

#[derive(Deserialize)]
struct Cell {
    #[serde(rename = "c")]
    layer: usize,
    x: f32,
    y: f32,
    #[serde(rename = "l")]
    width: f32,
    #[serde(rename = "h")]
    height: f32,
    #[serde(rename = "pied")]
    foot: f32,
    #[serde(rename = "ppm")]
    pixels_per_metre: f32,
}

#[derive(Deserialize)]
struct Series {
    /// By "species/age/variant".
    #[serde(rename = "images")]
    pictures: HashMap<String, Cell>,
}

#[derive(Deserialize)]
struct Atlas {
    #[serde(rename = "cote")]
    size: f32,
    series: HashMap<String, Series>,
}

static PICTURES: LazyLock<HashMap<String, Pictures>> = LazyLock::new(|| {
    let atlas: Atlas =
        serde_json::from_str(include_str!("../../../../../assets/sprites/trees/atlas/atlas.json"))
            .expect("assets/sprites/trees/atlas/atlas.json is not valid");
    let ages: Vec<String> = TreeAge::iter().map(|age| age.to_name()).collect();
    let mut all: HashMap<String, Pictures> = HashMap::new();
    for (series, name) in SERIES.iter().enumerate() {
        for (key, cell) in &atlas.series[*name].pictures {
            let mut parts = key.split('/');
            let (Some(species), Some(age), Some(variant)) = (parts.next(), parts.next(), parts.next()) else {
                panic!("{key} is not a species/age/variant");
            };
            let age = ages.iter().position(|a| a == age).expect("unknown age in the tree atlas");
            let variant: usize = variant.parse().expect("the variants of the tree atlas are numbers");
            all.entry(species.into()).or_default()[age][variant] = Picture {
                layer: series * LAYERS_PER_SERIES + cell.layer,
                uv: [cell.x, cell.y, cell.x + cell.width, cell.y + cell.height].map(|p| p / atlas.size),
                width: cell.width / cell.pixels_per_metre,
                height: cell.height / cell.pixels_per_metre,
                foot: cell.foot / cell.pixels_per_metre,
            };
        }
    }
    all
});

/// The pictures of a species, if it was painted.
pub fn pictures(slug: &str) -> Option<&'static Pictures> {
    PICTURES.get(slug)
}

/// The files, until they are all there.
#[derive(Resource)]
pub struct TreeAtlasFiles(Vec<Handle<Image>>);

/// The finished texture.
#[derive(Resource)]
pub struct TreeAtlas(pub Handle<Image>);

pub fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let files = SERIES.iter().flat_map(|name| (0..LAYERS_PER_SERIES).map(move |i| format!("{name}_{i}")));
    commands.insert_resource(TreeAtlasFiles(
        files
            .map(|file| {
                assets.load_with_settings(
                    format!("sprites/trees/atlas/{file}.png"),
                    |settings: &mut ImageLoaderSettings| settings.asset_usage = RenderAssetUsages::MAIN_WORLD,
                )
            })
            .collect(),
    ));
}

pub fn join(mut commands: Commands, files: Option<Res<TreeAtlasFiles>>, mut images: ResMut<Assets<Image>>) {
    let Some(files) = files else { return };
    let layers: Vec<&Image> = files.0.iter().filter_map(|h| images.get(h)).collect();
    if layers.len() < files.0.len() {
        return;
    }
    let started = std::time::Instant::now();
    let atlas = with_mipmaps(&layers);
    let megabytes = atlas.data.as_ref().map_or(0, Vec::len) / (1024 * 1024);
    info!("Tree atlas: {megabytes} MB in {:.0} ms", started.elapsed().as_secs_f32() * 1000.0);
    commands.insert_resource(TreeAtlas(images.add(atlas)));
    commands.remove_resource::<TreeAtlasFiles>();
}

fn with_mipmaps(layers: &[&Image]) -> Image {
    let size = layers[0].width();
    let colors = Colors::new();
    let data = ComputeTaskPool::get_or_init(Default::default).scope(|scope| {
        for layer in layers {
            assert_eq!((layer.width(), layer.height()), (size, size), "wrong size in the tree atlas");
            assert_eq!(layer.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
            let pixels = layer.data.as_ref().expect("tree atlas file without pixels");
            let colors = &colors;
            scope.spawn(async move { colors.levels(pixels, size as usize) });
        }
    });
    let mut atlas = Image::new_uninit(
        Extent3d { width: size, height: size, depth_or_array_layers: layers.len() as u32 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    atlas.data = Some(data.concat());
    atlas.texture_descriptor.mip_level_count = LEVELS;
    atlas.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    atlas
}

/// From sRGB bytes to light and back.
struct Colors {
    light: [f32; 256],
    byte: Vec<u8>,
}

impl Colors {
    const STEPS: usize = 1 << 14;

    fn new() -> Self {
        let light = std::array::from_fn(|i| Color::srgb_u8(i as u8, 0, 0).to_linear().red);
        let byte = (0..=Self::STEPS)
            .map(|i| {
                let color = Color::linear_rgb(i as f32 / Self::STEPS as f32, 0.0, 0.0);
                (color.to_srgba().red * 255.0).round() as u8
            })
            .collect();
        Self { light, byte }
    }

    fn to_byte(&self, light: f32) -> u8 {
        self.byte[(light * Self::STEPS as f32 + 0.5) as usize]
    }

    /// All the levels of a layer, one after the other. The colours are multiplied by the
    /// alpha, for the empty pixels not to darken the edges; the shader divides them.
    fn levels(&self, pixels: &[u8], mut size: usize) -> Vec<u8> {
        let mut data = Vec::with_capacity(pixels.len() * 4 / 3);
        for p in pixels.chunks_exact(4) {
            let alpha = p[3] as f32 / 255.0;
            data.extend([0, 1, 2].map(|i| self.to_byte(self.light[p[i] as usize] * alpha)));
            data.push(p[3]);
        }
        let mut start = 0;
        for _ in 1..LEVELS {
            let end = data.len();
            for y in (0..size).step_by(2) {
                for x in (0..size).step_by(2) {
                    let at = |x: usize, y: usize| start + (y * size + x) * 4;
                    let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                    for i in 0..3 {
                        let light: f32 = four.iter().map(|p| self.light[data[p + i] as usize]).sum();
                        data.push(self.to_byte(light / 4.0));
                    }
                    let alpha: u32 = four.iter().map(|p| data[p + 3] as u32).sum();
                    data.push(((alpha + 2) / 4) as u8);
                }
            }
            start = end;
            size /= 2;
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_species_is_painted() {
        let data = include_str!("../../../../../tools/game_seed/data/trees.json");
        let data: serde_json::Value = serde_json::from_str(data).unwrap();
        for tree in data["tree_types"].as_array().unwrap() {
            let slug = tree["slug"].as_str().unwrap();
            let all = pictures(slug).unwrap_or_else(|| panic!("no picture of {slug}"));
            for picture in all.iter().flatten() {
                assert!(picture.height > 0.0 && picture.layer < 4, "{slug}");
                assert!(picture.uv.iter().all(|p| (0.0..=1.0).contains(p)), "{slug}");
            }
        }
    }

    #[test]
    fn empty_pixels_do_not_darken_the_smaller_levels() {
        // One red pixel out of four, on black.
        let mut pixels = vec![0; 8 * 8 * 4];
        for y in (0..8).step_by(2) {
            for x in (0..8).step_by(2) {
                pixels[(y * 8 + x) * 4..][..4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        let data = Colors::new().levels(&pixels, 8);
        assert_eq!(data.len(), (64 + 16 + 4 + 1) * 4);
        let [red, _, _, alpha] = data[64 * 4..][..4] else { unreachable!() };
        assert_eq!(alpha, 64);
        // Divided by the alpha, it is as red as before.
        let light = Color::srgb_u8(red, 0, 0).to_linear().red / (alpha as f32 / 255.0);
        assert!((light - 1.0).abs() < 0.02, "{light}");
    }
}
