//! Every color, size and font of the interface (docs/direction/interface/charte.md).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;

const fn rgb(hex: u32) -> Color {
    Color::srgb(
        (hex >> 16 & 255) as f32 / 255.0,
        (hex >> 8 & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    )
}

pub const TEXT: Color = rgb(0xf7efde);
pub const MUTED: Color = rgb(0xcfcdbd);
pub const ACCENT: Color = rgb(0xf2c14e);
pub const ON_ACCENT: Color = rgb(0x2a1d00);
/// The ground of a number that asks for something.
pub const WARN: Color = rgb(0xffdf80);
pub const GOOD: Color = rgb(0xa5e0b0);
pub const BAD: Color = rgb(0xffb98a);
pub const BREATH: Color = rgb(0x8fc7ef);
pub const ACTIVE: Color = rgb(0xf3ead6);
pub const ON_ACTIVE: Color = rgb(0x1c2629);
/// Buttons laid on the map, tooltips, tags.
pub const SOLID: Color = rgb(0x15191b);
pub const OUTLINE: Color = rgb(0x10181a);
pub const ALERT: Color = rgb(0xcc3f0a);

// The charter gives these alphas for sRGB blending. Bevy blends in linear light:
// the values below look the same on the fabric.
/// White at 10 %.
pub const QUIET: Color = Color::srgba(1.0, 1.0, 1.0, 0.032);
/// White at 17 %.
pub const LINE: Color = Color::srgba(1.0, 1.0, 1.0, 0.061);
/// White at 34 %.
pub const LINE_STRONG: Color = Color::srgba(1.0, 1.0, 1.0, 0.162);
/// Black at 27 %.
pub const WELL: Color = Color::srgba(0.0, 0.0, 0.0, 0.43);
/// Black at 45 %.
pub const SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.73);

pub const TITLE: f32 = 25.0;
pub const BIG_TITLE: f32 = 32.0;
pub const BODY: f32 = 16.0;
pub const SMALL: f32 = 13.0;

/// Smallest side of anything clickable.
pub const TARGET: f32 = 44.0;
/// Padding of a panel, clear of its seam.
pub const PADDING: f32 = 13.0;
pub const GAP: f32 = 8.0;
pub const RADIUS: f32 = 5.0;
pub const BUTTON_RADIUS: f32 = 3.0;

/// The colors of every domain until the server sends those of its emblem: red and gold.
pub const EMBLEM: [Srgba; 2] = [
    Srgba::rgb(184.0 / 255.0, 50.0 / 255.0, 58.0 / 255.0),
    Srgba::rgb(224.0 / 255.0, 160.0 / 255.0, 47.0 / 255.0),
];

pub type Words = (Text, TextFont, TextColor);

/// Fonts and domain colors. Handles are cheap to clone.
#[derive(Resource, Clone)]
pub struct Theme {
    assets: AssetServer,
    /// Every image shown once: dropped, it would blink at each redraw while it loads again.
    images: Arc<Mutex<HashMap<String, Handle<Image>>>>,
    title: Handle<Font>,
    text: Handle<Font>,
    bold: Handle<Font>,
    /// Main actions and the thread of panels.
    pub domain: Color,
    pub fabric: Color,
}

impl FromWorld for Theme {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>().clone();
        Self {
            title: assets.load("fonts/GrenzeGotisch-SemiBold.ttf"),
            text: assets.load("fonts/AlegreyaSans-Regular.ttf"),
            bold: assets.load("fonts/AlegreyaSans-Bold.ttf"),
            assets,
            images: default(),
            domain: EMBLEM[0].into(),
            fabric: fabric_color(EMBLEM[0], EMBLEM[1], 0.3),
        }
    }
}

impl Theme {
    pub fn title(&self, text: impl Into<String>, size: f32) -> Words {
        words(&self.title, FontWeight::SEMIBOLD, text.into(), size, TEXT)
    }

    pub fn text(&self, text: impl Into<String>, color: Color) -> Words {
        words(&self.text, FontWeight::NORMAL, text.into(), BODY, color)
    }

    pub fn bold(&self, text: impl Into<String>, size: f32, color: Color) -> Words {
        words(&self.bold, FontWeight::BOLD, text.into(), size, color)
    }

    /// A white glyph of `assets/ui/glyphs`, tinted.
    pub fn icon(&self, name: &str, size: f32, color: Color) -> (ImageNode, Node) {
        (
            ImageNode::new(self.image(&format!("ui/glyphs/{name}.png"))).with_color(color),
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.0,
                ..default()
            },
        )
    }

    pub fn image(&self, path: &str) -> Handle<Image> {
        let mut images = self.images.lock().expect("no one panics with the images");
        images
            .entry(path.to_owned())
            .or_insert_with(|| self.assets.load(path.to_owned()))
            .clone()
    }
}

fn words(
    font: &Handle<Font>,
    weight: FontWeight,
    text: String,
    font_size: f32,
    color: Color,
) -> Words {
    (
        Text(text),
        TextFont {
            font: font.clone(),
            weight,
            font_size,
            ..default()
        },
        TextColor(color),
    )
}

/// Fabric of a domain, from the two colors of its emblem and a tint from 0 to 1.
pub fn fabric_color(first: Srgba, second: Srgba, tint: f32) -> Color {
    let luma = |c: Vec3| c.dot(vec3(0.3, 0.59, 0.11));
    let base = vec3(42.0, 57.0, 61.0).lerp(vec3(56.0, 54.0, 51.0), (tint / 0.3).min(1.0));
    let half = (first.to_vec3() + second.to_vec3()) * 127.5;
    let light = luma(half).max(1.0);
    let vivid = (half * 0.82 + 0.18 * light) * luma(base) / light;
    let c = base.lerp(vivid.min(Vec3::splat(120.0)), tint) / 255.0;
    Color::srgb(c.x, c.y, c.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tints_match_the_charter() {
        let (red, gold) = (Srgba::rgb_u8(184, 50, 58), Srgba::rgb_u8(224, 160, 47));
        let fabric = |tint| {
            fabric_color(red, gold, tint)
                .to_srgba()
                .to_u8_array_no_alpha()
        };
        assert_eq!(fabric(0.0), [42, 57, 61]);
        assert_eq!(fabric(0.3), [63, 52, 44]);
        assert_eq!(fabric(1.0), [80, 46, 28]);
    }
}
