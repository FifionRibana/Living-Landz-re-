// The sky over the map: the finished picture of the world, before the interface.
// Port of the part of docs/direction/rendu/meteo.frag.glsl that needs nothing but that
// picture. What it does to the ground (snow, ice, floods, drought) is not here.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import bevy_sprite::mesh2d_view_bindings::globals
#import "shaders/rendu_carte.wgsl"::hash21

struct Weather {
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
    // World units per pixel.
    zoom: f32,
    // Middle of the screen in the world, y down.
    center: vec2<f32>,
    // In pixels.
    screen: vec2<f32>,
    // How far the clouds and the snow have gone: the wind may change without a jump.
    clouds_at: f32,
    _pad: f32,
    flakes_at: vec2<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var scene: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var scene_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> w: Weather;

const WIND = vec2(1.0, 0.22);
const GREY = vec3(0.3, 0.59, 0.11);

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
               mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x), u.y);
}

fn fbm(start: vec2<f32>) -> f32 {
    var p = start;
    var sum = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i++) {
        sum += a * noise(p);
        p = vec2(0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y) * 2.03 + 7.1;
        a *= 0.5;
    }
    return sum;
}

/// Noise laid on the ground, moved by `shift`. It grows as the map is seen from further
/// away, so that clouds never turn into dust.
fn on_ground(ground: vec2<f32>, size: vec2<f32>, shift: vec2<f32>) -> f32 {
    let level = log2(max(w.zoom, 1.0));
    let near = ground * size / exp2(floor(level));
    return mix(fbm(near - shift), fbm(near * 0.5 - shift), fract(level));
}

/// A curtain of drops: thin strokes in a slanted grid.
fn curtain(at: vec2<f32>, side: f32, speed: f32, density: f32, slant: f32, seed: f32) -> f32 {
    var q = vec2(at.x + at.y * slant, at.y) / vec2(side, side * 7.0);
    q.y -= globals.time * speed;
    q.y += hash21(vec2(floor(q.x), seed)) * 17.0;
    let i = floor(q);
    let f = fract(q);
    let x = abs(f.x - 0.25 - 0.5 * hash21(i + seed));
    return step(1.0 - density, hash21(i + seed * 3.7)) * (1.0 - smoothstep(0.0, 0.09, x))
         * smoothstep(0.0, 0.25, f.y) * (1.0 - smoothstep(0.45, 0.62, f.y));
}

/// Dots scattered in a grid that has moved by `gone` cells.
fn dots(p: vec2<f32>, side: f32, gone: vec2<f32>, density: f32, radius: f32, seed: f32) -> f32 {
    var q = p / side - gone;
    q.x += sin(globals.time * 0.7 + q.y * 0.8 + seed) * 0.25;
    let i = floor(q);
    let c = vec2(0.25 + 0.5 * hash21(i + seed), 0.25 + 0.5 * hash21(i + seed + 9.0));
    return step(1.0 - density, hash21(i + seed * 5.1)) * (1.0 - smoothstep(radius * 0.35, radius, length(fract(q) - c)));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let picture = textureSampleLevel(scene, scene_sampler, in.uv, 0.0).rgb;
    let t = globals.time;
    let px = in.uv * w.screen;
    let ground = w.center + (px - 0.5 * w.screen) * w.zoom;

    // The settings were chosen on sRGB colours.
    var a = pow(picture, vec3(1.0 / 2.2));

    // ---- light on the ground
    a *= 1.0 + w.wind * 0.13 / max(w.zoom, 1.0) * (smoothstep(0.35, 0.8, noise(ground * vec2(0.012, 0.02) - WIND * t * 0.9)) - 0.4);
    let wet = saturate(w.rain * 1.3 + w.storm * 0.4);
    a = mix(a, a * a * 1.05 + a * 0.10, wet * 0.42);
    if (w.clouds > 0.0) {
        let shade = smoothstep(0.62 - 0.42 * w.clouds, 0.80 - 0.30 * w.clouds, on_ground(ground, vec2(0.0052), WIND * w.clouds_at));
        a *= 1.0 - shade * mix(0.36, 0.16, smoothstep(0.7, 1.0, w.clouds)) * saturate(w.clouds * 10.0);
    }
    a = mix(vec3(dot(a, GREY)), a, w.vividness) * w.light;
    let tone = select(vec3(0.86, 0.96, 1.12), vec3(1.12, 1.01, 0.84), w.warmth > 0.0);
    a *= mix(vec3(1.0), tone, abs(w.warmth));
    a *= mix(vec3(1.0), vec3(0.27, 0.34, 0.56), w.night);

    // ---- what floats
    if (w.fog + w.rain > 0.0) {
        let bank = on_ground(ground, vec2(0.0045, 0.0085), WIND * w.clouds_at) + 0.35 * on_ground(ground, vec2(0.02), -WIND * t * 0.03);
        a = mix(a, vec3(0.80, 0.82, 0.82) * mix(1.0, 0.45, w.night), clamp(w.fog * (0.30 + 1.05 * bank), 0.0, 0.94));
        a = mix(a, vec3(0.62, 0.67, 0.70) * mix(1.0, 0.45, w.night), w.rain * 0.20 * (0.6 + 0.6 * bank));
    }

    // ---- what falls, on the screen and not on the map
    let glow = mix(1.0, 0.5, w.night);
    if (w.rain > 0.0) {
        let slant = mix(0.10, 0.62, w.wind);
        let drops = curtain(px, 5.0, 2.5, 0.30, slant, 1.0) * 0.30
                  + curtain(px, 8.0, 2.2, 0.34, slant, 2.0) * 0.42 * smoothstep(0.2, 0.3, w.rain)
                  + curtain(px, 13.0, 1.9, 0.30, slant, 3.0) * 0.50 * smoothstep(0.5, 0.6, w.rain);
        a = mix(a, vec3(0.80, 0.86, 0.90) * glow, clamp(drops * smoothstep(0.0, 0.35, w.rain), 0.0, 0.7));
    }
    if (w.flakes > 0.0) {
        let snow = dots(px, 11.0, w.flakes_at, 0.55, 0.16, 1.0) * 0.7
                 + dots(px, 19.0, w.flakes_at * 0.9, 0.50, 0.15, 2.0)
                 + dots(px, 31.0, w.flakes_at * 0.8, 0.45, 0.13, 3.0);
        a = mix(a, vec3(0.97) * glow, saturate(snow) * smoothstep(0.0, 0.3, w.flakes) * mix(0.75, 0.95, w.flakes));
        let gust = fbm(vec2(px.x * 0.006 - t * 0.9, px.y * 0.02));
        a = mix(a, vec3(0.88, 0.91, 0.94) * glow, clamp(w.flakes * w.wind * (0.25 + 0.95 * gust), 0.0, 0.9));
    }
    if (w.hail > 0.0) {
        let falling = dots(px, 20.0, vec2(0.5, 5.2) * t, 0.42, 0.11, 4.0) + dots(px, 30.0, vec2(0.4, 4.6) * t, 0.40, 0.10, 5.0);
        let bouncing = dots(px, 9.0, vec2(0.0), 0.22 * step(0.4, fract(t * 3.0)), 0.2, floor(t * 6.0));
        a = mix(a, vec3(0.94, 0.96, 0.98) * glow, saturate(falling + bouncing) * w.hail);
    }
    let leaves = 0.34 * w.wind * (1.0 - w.flakes) * (1.0 - w.rain * 0.6);
    a = mix(a, vec3(0.50, 0.36, 0.18) * glow, dots(px, 46.0, w.flakes_at, leaves, 0.045, 8.0));

    // ---- lightning
    if (w.storm > 0.0) {
        let turn = floor(t * 0.42);
        let f = fract(t * 0.42);
        let flash = w.storm * step(0.42, hash21(vec2(turn, 3.0)))
                  * (1.0 - smoothstep(0.0, 0.12, f) + 0.7 * (1.0 - smoothstep(0.0, 0.05, abs(f - 0.17))));
        let foot = w.screen * vec2(0.13 + 0.75 * hash21(vec2(turn, 7.0)), 0.31 + 0.46 * hash21(vec2(turn, 8.0)));
        let x = foot.x + 60.0 * (noise(vec2(px.y * 0.022, turn)) - 0.5) + 22.0 * (noise(vec2(px.y * 0.09, turn + 4.0)) - 0.5);
        let bolt = 1.0 - smoothstep(0.2, 1.6, abs(px.x - x)) + 0.35 * (1.0 - smoothstep(0.0, 16.0, abs(px.x - x)));
        a += flash * (0.24 * vec3(0.8, 0.86, 1.0) + bolt * step(px.y, foot.y) * vec3(0.95, 0.96, 1.0));
        a += flash * 0.5 * (1.0 - smoothstep(0.0, 46.0, length((px - vec2(x, foot.y)) * vec2(1.0, 2.0)))) * vec3(1.0, 0.9, 0.7);
    }
    return vec4(pow(saturate(a), vec3(2.2)), 1.0);
}
