use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use shared::people::Link;

use crate::ui::theme::{self, Theme};

/// The skills, clockwise from the top and from the hub outwards, then those around the portrait.
pub const PIECES: [&str; 28] = [
    "smithing",
    "smelting",
    "cooking",
    "jewelry",
    "tailoring",
    "luthiery",
    "carpentry",
    "masonry",
    "fortification",
    "meleeCombat",
    "rangedCombat",
    "command",
    "exploration",
    "surveying",
    "navigation",
    "farming",
    "husbandry",
    "hunting",
    "lumberjacking",
    "mining",
    "earthworks",
    "trade",
    "administration",
    "preaching",
    "herbalism",
    "medicine",
    "astrology",
    "writing",
];
/// Of the families, in the same order: Terre et Récolte has two sectors.
const COLORS: [u32; 9] = [
    0xe0673a, 0xc79a3a, 0x9a7048, 0xb8303f, 0x3585b8, 0x4f9a35, 0x4f9a35, 0x7a55b8, 0x2f979c,
];
/// Radii for a wheel of radius 1, as in the shader.
const HUB: f32 = 0.19;
const RING: f32 = 0.2025;

#[derive(Clone, PartialEq, Default)]
pub struct Piece {
    pub name: String,
    pub level: f32,
    pub cap: f32,
    /// The link with the chosen one.
    pub link: Option<Link>,
    pub chosen: bool,
}

#[derive(Clone, Copy, ShaderType)]
struct WheelUniform {
    pieces: [Vec4; 28],
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct WheelMaterial {
    #[uniform(0)]
    params: WheelUniform,
}

impl UiMaterial for WheelMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/wheel.wgsl".into()
    }
}

/// The more skilled, the brighter. The chosen one is golden, its neighbours have a golden edge.
fn look(i: usize, piece: &Piece) -> Vec4 {
    let color = if piece.chosen {
        theme::ACCENT
    } else {
        let hex = COLORS[(i / 3).min(8)];
        let bright = if piece.link.is_some() {
            0.85
        } else {
            0.2 + 0.65 * (piece.level / 14.0).min(1.0)
        };
        let part = |shift: u32| (hex >> shift & 255) as f32 / 255.0 * bright;
        Color::srgb(part(16), part(8), part(0))
    };
    let edge = match piece.link {
        Some(Link::Strong) => 6.0,
        Some(Link::Medium) => 3.5,
        Some(Link::Weak) => 1.5,
        None => 0.0,
    };
    color.to_linear().to_vec3().extend(edge)
}

/// Where the words of a piece go, from the center of a wheel of radius 1.
fn middle(i: usize) -> Vec2 {
    let (turn, ring) = if i < 24 {
        ((i / 3) as f32 / 8.0, (i % 3 + 1) as f32)
    } else {
        ((i - 24) as f32 / 4.0, 0.0)
    };
    let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
    // On the sides the words follow each other on a line: one up, one down.
    let shift = if cos.abs() < 0.1 {
        [0.02, -0.09, 0.05, -0.06][ring as usize]
    } else {
        0.0
    };
    vec2(sin, -cos) * (HUB + RING * (ring + 0.5)) + vec2(0.0, shift)
}

/// The hub is left for a portrait: its size is `HUB` of the wheel. `mark` is what a piece carries
/// when it can be chosen; without it the wheel has no words.
pub fn wheel<'a, B: Bundle>(
    parent: &'a mut ChildSpawnerCommands,
    materials: &mut Assets<WheelMaterial>,
    theme: &Theme,
    pieces: &[Piece],
    size: f32,
    mark: Option<impl Fn(usize) -> B>,
) -> EntityCommands<'a> {
    let mut looks = [Vec4::ZERO; 28];
    for (i, piece) in pieces.iter().enumerate().take(28) {
        looks[i] = look(i, piece);
    }
    let mut wheel = parent.spawn((
        MaterialNode(materials.add(WheelMaterial {
            params: WheelUniform { pieces: looks },
        })),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
    let Some(mark) = mark else {
        return wheel;
    };
    wheel.with_children(|p| {
        for (i, piece) in pieces.iter().enumerate() {
            const WORDS: Vec2 = vec2(120.0, 42.0);
            let center = (middle(i) + 1.0) * size / 2.0 - WORDS / 2.0;
            let ink = match piece {
                Piece { chosen: true, .. } => theme::ON_ACCENT,
                Piece {
                    link: None, level, ..
                } if *level < 1.0 => theme::MUTED,
                _ => theme::TEXT,
            };
            p.spawn((
                Button,
                mark(i),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(center.x),
                    top: px(center.y),
                    width: px(WORDS.x),
                    height: px(WORDS.y),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..super::column(-2.0)
                },
            ))
            .with_children(|p| {
                let shade = |ink: Color| TextShadow {
                    offset: Vec2::splat(1.0),
                    color: if piece.chosen { Color::NONE } else { ink },
                };
                let words = |words, color| {
                    // On gold, dark words must not go over the edge.
                    let words: String = words;
                    let long = piece.chosen && words.chars().count() > 10;
                    let text = theme.bold(words, if long { 11.0 } else { 14.0 }, color);
                    (text, TextLayout::new_with_no_wrap(), shade(theme::OUTLINE))
                };
                p.spawn(words(piece.name.clone(), ink));
                p.spawn(super::row(4.0)).with_children(|p| {
                    p.spawn(words(format!("{:.0}", piece.level.floor()), ink));
                    if let Some(link) = piece.link {
                        p.spawn(words(crate::ui::text::link(link).into(), theme::ACCENT));
                    }
                });
            });
        }
    });
    wheel
}
