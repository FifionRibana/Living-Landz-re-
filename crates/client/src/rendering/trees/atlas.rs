//! The atlas of the trees, painted by docs/arbres/reference/atlas.py then arranged by
//! tools/tree_atlas/align_seasons.py: where each picture is, and its files joined in one
//! texture of four layers. A picture keeps its place all year: a new season only changes
//! the last two layers, never a mesh.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task, futures::check_ready};
use serde::Deserialize;
use shared::TreeAge;

use super::material::TreeMaterial;
use crate::ui::screens::clock::Season;

/// The evergreens that never change, then the others, at the same place in every season.
const SERIES: [&str; 2] = ["always", "seasons"];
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

/// The one to draw.
#[derive(Resource, PartialEq)]
pub struct TreeSeason(pub Season);

/// The files of a season, then the texture they are joined in.
#[derive(Resource)]
pub struct Loading {
    files: Vec<Handle<Image>>,
    texture: Option<Task<Image>>,
}

/// The finished texture.
#[derive(Resource)]
pub struct TreeAtlas(pub Handle<Image>);

pub fn file(season: Season) -> &'static str {
    match season {
        Season::Winter => "winter",
        Season::Spring => "spring",
        Season::Summer => "summer",
        Season::Autumn => "autumn",
    }
}

pub fn load(mut commands: Commands, assets: Res<AssetServer>, season: Res<TreeSeason>) {
    let names = ["always", file(season.0)];
    let files = names.iter().flat_map(|name| (0..LAYERS_PER_SERIES).map(move |i| format!("{name}_{i}")));
    let files = files.map(|file| {
        assets.load_with_settings(
            format!("sprites/trees/atlas/{file}.png"),
            |settings: &mut ImageLoaderSettings| settings.asset_usage = RenderAssetUsages::MAIN_WORLD,
        )
    });
    commands.insert_resource(Loading { files: files.collect(), texture: None });
}

/// Joins the files beside the game, which goes on with the season before.
pub fn join(
    mut commands: Commands,
    mut loading: ResMut<Loading>,
    atlas: Option<ResMut<TreeAtlas>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
) {
    if let Some(texture) = &mut loading.texture {
        let Some(texture) = check_ready(texture) else { return };
        let texture = images.add(texture);
        for (_, material) in materials.iter_mut() {
            material.atlas = texture.clone();
        }
        match atlas {
            Some(mut atlas) => atlas.0 = texture,
            None => commands.insert_resource(TreeAtlas(texture)),
        }
        commands.remove_resource::<Loading>();
    } else if loading.files.iter().all(|file| images.contains(file)) {
        let layers: Vec<Image> = loading.files.drain(..).filter_map(|file| images.remove(&file)).collect();
        loading.texture = Some(AsyncComputeTaskPool::get().spawn(async move {
            let started = std::time::Instant::now();
            let atlas = with_mipmaps(&layers);
            let megabytes = atlas.data.as_ref().map_or(0, Vec::len) / (1024 * 1024);
            info!("Tree atlas: {megabytes} MB in {:.0} ms", started.elapsed().as_secs_f32() * 1000.0);
            atlas
        }));
    }
}

/// Joins pictures of the same size in one texture, whose smaller levels have clean edges.
pub fn with_mipmaps(layers: &[Image]) -> Image {
    let (width, height) = (layers[0].width(), layers[0].height());
    let colors = Colors::new();
    let data = ComputeTaskPool::get_or_init(Default::default).scope(|scope| {
        for layer in layers {
            assert_eq!((layer.width(), layer.height()), (width, height), "wrong size in the atlas");
            assert_eq!(layer.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
            let pixels = layer.data.as_ref().expect("atlas file without pixels");
            let colors = &colors;
            scope.spawn(async move { colors.levels(pixels, width as usize, height as usize) });
        }
    });
    let mut atlas = Image::new_uninit(
        Extent3d { width, height, depth_or_array_layers: layers.len() as u32 },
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
    fn levels(&self, pixels: &[u8], mut width: usize, mut height: usize) -> Vec<u8> {
        let mut data = Vec::with_capacity(pixels.len() * 4 / 3);
        for p in pixels.chunks_exact(4) {
            let alpha = p[3] as f32 / 255.0;
            data.extend([0, 1, 2].map(|i| self.to_byte(self.light[p[i] as usize] * alpha)));
            data.push(p[3]);
        }
        let mut start = 0;
        for _ in 1..LEVELS {
            let end = data.len();
            for y in (0..height).step_by(2) {
                for x in (0..width).step_by(2) {
                    let at = |x: usize, y: usize| start + (y * width + x) * 4;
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
            (width, height) = (width / 2, height / 2);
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
        let data = Colors::new().levels(&pixels, 8, 8);
        assert_eq!(data.len(), (64 + 16 + 4 + 1) * 4);
        let [red, _, _, alpha] = data[64 * 4..][..4] else { unreachable!() };
        assert_eq!(alpha, 64);
        // Divided by the alpha, it is as red as before.
        let light = Color::srgb_u8(red, 0, 0).to_linear().red / (alpha as f32 / 255.0);
        assert!((light - 1.0).abs() < 0.02, "{light}");
    }

    #[test]
    fn every_season_has_its_files() {
        for season in Season::ALL {
            for i in 0..LAYERS_PER_SERIES {
                let path = format!("../../assets/sprites/trees/atlas/{}_{i}.png", file(season));
                assert!(std::path::Path::new(&path).exists(), "{path}");
            }
        }
    }
}
