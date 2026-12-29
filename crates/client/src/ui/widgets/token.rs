use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

/// A place takes the shape of what fills it.
#[derive(Clone, Copy)]
pub enum Shape {
    /// A person, or an empty place.
    Hexagon,
    /// An animal.
    Circle,
    /// A resource.
    Square,
    /// A hazard.
    Diamond,
}

#[derive(Clone)]
pub struct Token {
    pub shape: Shape,
    pub fill: Color,
    pub image: Option<Handle<Image>>,
    /// Edge color and how much of it is left, clockwise from the top.
    pub frame: Option<(Color, f32)>,
    /// The portrait empties from the top as health drops.
    pub health: f32,
    /// Color of another domain, at the bottom of the face.
    pub banner: Option<Color>,
}

impl Default for Token {
    fn default() -> Self {
        Self {
            shape: Shape::Hexagon,
            fill: crate::ui::theme::WELL,
            image: None,
            frame: None,
            health: 1.0,
            banner: None,
        }
    }
}

#[derive(Clone, Copy, ShaderType)]
struct TokenUniform {
    fill: Vec4,
    frame: Vec4,
    banner: Vec4,
    /// Shape, frame left, health, 1 with an image.
    params: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct TokenMaterial {
    #[uniform(0)]
    params: TokenUniform,
    #[texture(1)]
    #[sampler(2)]
    image: Option<Handle<Image>>,
}

impl UiMaterial for TokenMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/token.wgsl".into()
    }
}

pub fn token<'a>(
    parent: &'a mut ChildSpawnerCommands,
    materials: &mut Assets<TokenMaterial>,
    token: Token,
    size: Vec2,
) -> EntityCommands<'a> {
    let color = |c: Option<Color>| c.unwrap_or(Color::NONE).to_linear().to_vec4();
    let params = TokenUniform {
        fill: color(Some(token.fill)),
        frame: color(token.frame.map(|f| f.0)),
        banner: color(token.banner),
        params: vec4(
            token.shape as u32 as f32,
            token.frame.map_or(0.0, |f| f.1),
            token.health,
            token.image.is_some() as u32 as f32,
        ),
    };
    parent.spawn((
        MaterialNode(materials.add(TokenMaterial {
            params,
            image: token.image,
        })),
        Node {
            width: px(size.x),
            height: px(size.y),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ))
}
