//! The atlas of the animals, painted by docs/betes/reference/atlas.py: where each picture is.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;
use serde::Deserialize;

use crate::rendering::trees::with_mipmaps;

/// Lengths in real metres: they are drawn larger.
#[derive(Clone, Copy, Debug, Default)]
pub struct Picture {
    /// Left, top, right, bottom.
    pub uv: [f32; 4],
    pub size: Vec2,
    /// The middle of the feet, from the left edge and from the bottom.
    pub foot: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Stand,
    Graze,
    Walk1,
    Walk2,
}

#[derive(Deserialize)]
struct Atlas {
    px_per_metre: f32,
    size: [f32; 2],
    /// By "species/pose".
    images: HashMap<String, Cell>,
}

#[derive(Deserialize)]
struct Cell {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    foot_x: f32,
    foot_y: f32,
}

/// By species, then pose.
static PICTURES: LazyLock<HashMap<String, [Picture; 4]>> = LazyLock::new(|| {
    let atlas: Atlas = serde_json::from_str(include_str!("../../../../../assets/sprites/beasts/beasts.json"))
        .expect("assets/sprites/beasts/beasts.json is not valid");
    let [width, height] = atlas.size;
    let mut all: HashMap<String, [Picture; 4]> = HashMap::new();
    for (key, cell) in &atlas.images {
        let (species, pose) = key.split_once('/').expect("a species/pose");
        let pose = ["stand", "graze", "walk1", "walk2"].iter().position(|name| *name == pose).expect("a known pose");
        all.entry(species.into()).or_default()[pose] = Picture {
            uv: [cell.x / width, cell.y / height, (cell.x + cell.w) / width, (cell.y + cell.h) / height],
            size: Vec2::new(cell.w, cell.h) / atlas.px_per_metre,
            foot: Vec2::new(cell.foot_x, cell.h - cell.foot_y) / atlas.px_per_metre,
        };
    }
    all
});

pub fn picture(slug: &str, pose: Pose) -> Option<&'static Picture> {
    Some(&PICTURES.get(slug)?[pose as usize])
}

/// The file, then the texture made from it.
#[derive(Resource)]
pub struct Loading(Handle<Image>);

#[derive(Resource)]
pub struct BeastAtlas(pub Handle<Image>);

pub fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let file = assets.load_with_settings("sprites/beasts/beasts.png", |settings: &mut ImageLoaderSettings| {
        settings.asset_usage = RenderAssetUsages::MAIN_WORLD
    });
    commands.insert_resource(Loading(file));
}

pub fn finish(mut commands: Commands, loading: Res<Loading>, mut images: ResMut<Assets<Image>>) {
    if let Some(file) = images.remove(&loading.0) {
        let atlas = images.add(with_mipmaps(&[file]));
        commands.insert_resource(BeastAtlas(atlas));
        commands.remove_resource::<Loading>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::wildlife::LOOKS;

    #[test]
    fn every_animal_is_painted_in_four_poses() {
        assert_eq!(LOOKS.len(), 21);
        for look in LOOKS.iter() {
            for pose in [Pose::Stand, Pose::Graze, Pose::Walk1, Pose::Walk2] {
                let picture = picture(&look.slug, pose).unwrap_or_else(|| panic!("no picture of {}", look.slug));
                assert!(picture.size.min_element() > 0.0 && picture.foot.y >= 0.0, "{} {pose:?}", look.slug);
                assert!(picture.uv.iter().all(|p| (0.0..=1.0).contains(p)), "{} {pose:?}", look.slug);
            }
        }
    }
}
