//! The weather: the finished picture of the map goes through one shader before it is shown
//! under the interface. A kind of weather is a list of settings, so going from one to the
//! next is sliding from list to list. The server knows no weather yet: it is chosen in the
//! debug settings.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{Material2d, Material2dPlugin};

use crate::camera::MainCamera;
use crate::ui::text::Key;

/// Seconds to slide to about two thirds of the way.
const SLIDE: f32 = 1.5;

/// What the sky does, each from 0 to 1. Light and vividness are 1 in plain weather, warmth
/// goes from -1 (cold) to 1.
#[derive(Clone, Copy, PartialEq)]
pub struct Sky {
    rain: f32,
    flakes: f32,
    hail: f32,
    wind: f32,
    clouds: f32,
    light: f32,
    vividness: f32,
    warmth: f32,
    fog: f32,
    storm: f32,
    night: f32,
}

const PLAIN: Sky = Sky {
    rain: 0.0,
    flakes: 0.0,
    hail: 0.0,
    wind: 0.0,
    clouds: 0.0,
    light: 1.0,
    vividness: 1.0,
    warmth: 0.0,
    fog: 0.0,
    storm: 0.0,
    night: 0.0,
};

#[rustfmt::skip]
pub const KINDS: [(Key, Sky); 14] = [
    (Key::NoWeather, PLAIN),
    (Key::Sunny, Sky { light: 1.06, vividness: 1.1, warmth: 0.3, ..PLAIN }),
    (Key::Cloudy, Sky { clouds: 0.4, wind: 0.15, ..PLAIN }),
    (Key::Overcast, Sky { clouds: 0.95, light: 0.88, vividness: 0.8, warmth: -0.15, ..PLAIN }),
    (Key::Fog, Sky { fog: 0.8, light: 0.95, vividness: 0.7, ..PLAIN }),
    (Key::Drizzle, Sky { rain: 0.2, clouds: 0.8, light: 0.88, vividness: 0.75, warmth: -0.2, fog: 0.15, ..PLAIN }),
    (Key::Rain, Sky { rain: 0.65, wind: 0.2, clouds: 0.9, light: 0.8, vividness: 0.65, warmth: -0.25, ..PLAIN }),
    (Key::Monsoon, Sky { rain: 1.0, wind: 0.4, clouds: 1.0, light: 0.72, vividness: 0.6, warmth: -0.1, fog: 0.15, ..PLAIN }),
    (Key::Storm, Sky { rain: 0.8, wind: 0.6, clouds: 1.0, light: 0.62, vividness: 0.6, warmth: -0.3, storm: 1.0, ..PLAIN }),
    (Key::Hail, Sky { hail: 1.0, rain: 0.2, wind: 0.3, clouds: 0.95, light: 0.78, vividness: 0.7, warmth: -0.2, ..PLAIN }),
    (Key::Snow, Sky { flakes: 0.6, clouds: 0.9, light: 0.95, vividness: 0.7, warmth: -0.3, ..PLAIN }),
    (Key::Blizzard, Sky { flakes: 1.0, wind: 1.0, clouds: 1.0, light: 0.9, vividness: 0.5, warmth: -0.4, fog: 0.3, ..PLAIN }),
    (Key::Windy, Sky { wind: 0.7, clouds: 0.5, ..PLAIN }),
    (Key::Gale, Sky { rain: 0.5, wind: 1.0, clouds: 1.0, light: 0.72, vividness: 0.65, warmth: -0.2, ..PLAIN }),
];

impl Sky {
    fn toward(self, to: Sky, share: f32) -> Sky {
        let mix = |a: f32, b: f32| {
            let value = a.lerp(b, share);
            // Arrive one day: the shader skips what is at 0.
            if (value - b).abs() < 0.002 { b } else { value }
        };
        Sky {
            rain: mix(self.rain, to.rain),
            flakes: mix(self.flakes, to.flakes),
            hail: mix(self.hail, to.hail),
            wind: mix(self.wind, to.wind),
            clouds: mix(self.clouds, to.clouds),
            light: mix(self.light, to.light),
            vividness: mix(self.vividness, to.vividness),
            warmth: mix(self.warmth, to.warmth),
            fog: mix(self.fog, to.fog),
            storm: mix(self.storm, to.storm),
            night: mix(self.night, to.night),
        }
    }
}

/// The weather asked for.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct Weather {
    /// In [`KINDS`].
    pub kind: usize,
    /// From 0 to 1.
    pub strength: f32,
    pub night: bool,
}

impl Weather {
    /// Whether snow falls. The roofs follow it until the server tells where snow lies.
    pub fn snows(self) -> bool {
        self.sky().flakes > 0.0
    }

    fn sky(self) -> Sky {
        let sky = PLAIN.toward(KINDS[self.kind].1, self.strength);
        Sky { night: if self.night { 1.0 } else { 0.0 }, ..sky }
    }
}

/// Same fields as in weather.wgsl.
#[derive(Clone, Copy, Default, ShaderType)]
struct WeatherParams {
    rain: f32,
    flakes: f32,
    hail: f32,
    wind: f32,
    clouds: f32,
    light: f32,
    vividness: f32,
    warmth: f32,
    fog: f32,
    storm: f32,
    night: f32,
    zoom: f32,
    center: Vec2,
    screen: Vec2,
    clouds_at: f32,
    _pad: f32,
    flakes_at: Vec2,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct WeatherMaterial {
    #[texture(0)]
    #[sampler(1)]
    scene: Handle<Image>,
    #[uniform(2)]
    params: WeatherParams,
}

impl Material2d for WeatherMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/weather.wgsl".into()
    }
}

/// Over the plain picture of the map, hidden in plain weather.
#[derive(Component)]
struct WeatherLayer;

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<WeatherMaterial>::default())
            .insert_resource(Weather { kind: 0, strength: 1.0, night: false })
            .add_systems(Update, slide);
    }
}

/// Bundle drawn in front of the picture of the map, `screen` pixels large.
pub fn weather_layer(
    scene: Handle<Image>,
    screen: Vec2,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<WeatherMaterial>,
) -> impl Bundle {
    let params = WeatherParams { screen, ..default() };
    (
        WeatherLayer,
        Mesh2d(meshes.add(Rectangle::from_size(screen))),
        MeshMaterial2d(materials.add(WeatherMaterial { scene, params })),
        Transform::from_xyz(0.0, 0.0, 0.5),
        Visibility::Hidden,
        Pickable::IGNORE,
    )
}

fn slide(
    time: Res<Time>,
    weather: Res<Weather>,
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    mut layer: Query<(&MeshMaterial2d<WeatherMaterial>, &mut Visibility), With<WeatherLayer>>,
    mut materials: ResMut<Assets<WeatherMaterial>>,
    mut now: Local<Option<Sky>>,
) {
    let (Ok((camera, Projection::Orthographic(lens))), Ok((material, mut visibility))) =
        (camera.single(), layer.single_mut())
    else {
        return;
    };
    let before = now.unwrap_or(PLAIN);
    let sky = before.toward(weather.sky(), 1.0 - (-time.delta_secs() / SLIDE).exp());
    *now = Some(sky);
    visibility.set_if_neq(if sky == PLAIN { Visibility::Hidden } else { Visibility::Inherited });
    if sky == PLAIN {
        return;
    }
    let Some(material) = materials.get_mut(&material.0) else {
        return;
    };
    let old = material.params;
    let dt = time.delta_secs();
    material.params = WeatherParams {
        rain: sky.rain,
        flakes: sky.flakes,
        hail: sky.hail,
        wind: sky.wind,
        clouds: sky.clouds,
        light: sky.light,
        vividness: sky.vividness,
        warmth: sky.warmth,
        fog: sky.fog,
        storm: sky.storm,
        night: sky.night,
        zoom: lens.scale,
        center: Vec2::new(camera.translation.x, -camera.translation.y),
        clouds_at: old.clouds_at + dt * (0.018 + 0.06 * sky.wind),
        flakes_at: old.flakes_at + dt * Vec2::new(0.25 + 1.9 * sky.wind, 0.55 + 0.35 * sky.wind),
        ..old
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_ends_exactly_on_the_weather() {
        let storm = Weather { kind: 8, strength: 1.0, night: true }.sky();
        let mut sky = PLAIN;
        for _ in 0..1000 {
            sky = sky.toward(storm, 0.02);
        }
        assert!(sky == storm);
        assert!(Weather { kind: 8, strength: 0.0, night: false }.sky() == PLAIN);
    }
}
