//! The cloth every panel is cut from: grain, tint, corners, seam and domain thread.

use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;

use super::theme::{self, Theme};

/// Height of the domain thread.
pub const THREAD: f32 = 3.0;

#[derive(Clone, Copy, ShaderType)]
struct FabricUniform {
    /// sRGB: the charter multiplies the grain in sRGB.
    fabric: Vec4,
    thread: Vec4,
    /// Thread height at the top and at the bottom.
    thread_height: Vec2,
    /// Physical pixels per logical pixel.
    scale: f32,
    radius: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct FabricMaterial {
    #[uniform(0)]
    params: FabricUniform,
    #[texture(1)]
    #[sampler(2)]
    grain: Handle<Image>,
}

impl UiMaterial for FabricMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/fabric.wgsl".into()
    }
}

/// One material for each cut, shared by every node that uses it.
#[derive(Resource)]
pub struct Fabrics {
    pub panel: Handle<FabricMaterial>,
    pub header: Handle<FabricMaterial>,
    pub alert: Handle<FabricMaterial>,
    /// No thread: the pieces of the reduced header.
    pub plain: Handle<FabricMaterial>,
}

pub struct FabricPlugin;

impl Plugin for FabricPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<FabricMaterial>::default())
            .init_resource::<Theme>()
            .init_resource::<Fabrics>()
            .add_systems(Update, update_fabrics);
    }
}

impl FromWorld for Fabrics {
    fn from_world(world: &mut World) -> Self {
        let grain = world.resource::<AssetServer>().load_with_settings(
            "ui/fabric_grain.png",
            |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = false;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            },
        );
        let mut materials = world.resource_mut::<Assets<FabricMaterial>>();
        let mut cut = |top, bottom, radius| {
            materials.add(FabricMaterial {
                params: FabricUniform {
                    fabric: Vec4::ZERO,
                    thread: Vec4::ZERO,
                    thread_height: vec2(top, bottom),
                    scale: 1.0,
                    radius,
                },
                grain: grain.clone(),
            })
        };
        Self {
            panel: cut(THREAD, 0.0, theme::RADIUS),
            header: cut(0.0, THREAD, 0.0),
            alert: cut(THREAD, 0.0, theme::RADIUS),
            plain: cut(0.0, 0.0, theme::RADIUS),
        }
    }
}

/// Follow the domain's colors and the scale of the screen.
fn update_fabrics(
    theme: Res<Theme>,
    ui_scale: Res<UiScale>,
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    fabrics: Res<Fabrics>,
    mut materials: ResMut<Assets<FabricMaterial>>,
) {
    if !(theme.is_changed() || ui_scale.is_changed() || window.is_changed()) {
        return;
    }
    let srgb = |color: Color| color.to_srgba().to_vec4();
    let scale = window.scale_factor() * ui_scale.0;
    for (handle, thread) in [
        (&fabrics.panel, theme.domain),
        (&fabrics.header, theme.domain),
        (&fabrics.alert, theme::ALERT),
        (&fabrics.plain, theme.domain),
    ] {
        let Some(old) = materials.get(handle).map(|m| m.params) else {
            continue;
        };
        let (fabric, thread) = (srgb(theme.fabric), srgb(thread));
        if (old.fabric, old.thread, old.scale) != (fabric, thread, scale)
            && let Some(material) = materials.get_mut(handle)
        {
            material.params = FabricUniform {
                fabric,
                thread,
                scale,
                ..old
            };
        }
    }
}
