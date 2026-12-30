// A person, an animal, a resource or a hazard, in the shape of its place.
#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Token {
    fill: vec4<f32>,
    frame: vec4<f32>,
    banner: vec4<f32>,
    params: vec4<f32>, // shape, frame left, health, 1 with an image
}

@group(1) @binding(0) var<uniform> m: Token;
@group(1) @binding(1) var image: texture_2d<f32>;
@group(1) @binding(2) var image_sampler: sampler;

const OUTLINE = vec3(0.0052, 0.0091, 0.0103);
const TRACK = vec3(0.09, 0.09, 0.095);
const WOUND = vec3(1.0, 0.1, 0.08);
const TAU = 6.2831853;

/// Distance to the edge, negative inside, for a shape of half width 1.
fn shape_distance(p: vec2<f32>, shape: f32) -> f32 {
    let a = abs(p);
    if shape < 0.5 { return max(a.x, a.x * 0.5 + a.y * 0.8660254) - 1.0; }
    if shape < 1.5 { return length(p) - 1.0; }
    if shape < 2.5 { return max(a.x, a.y) - 1.0; }
    return (a.x + a.y - 1.0) * 0.7071068;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let unit = in.size.x * 0.5; // physical pixels
    let p = (in.uv - 0.5) * in.size / unit;
    let d = shape_distance(p, m.params.x);
    let with_image = m.params.w > 0.5;
    let framed = m.frame.a > 0.5;

    // Inside of the edge: the portrait, or the plain fill.
    var c = m.fill;
    if with_image {
        // Cover the token without stretching.
        let texture_size = vec2<f32>(textureDimensions(image));
        let zoom = max(in.size.x / texture_size.x, in.size.y / texture_size.y);
        let uv = 0.5 + (in.uv - 0.5) * in.size / (texture_size * zoom);
        c = vec4(textureSample(image, image_sampler, uv).rgb, 1.0);
        let lost = 1.0 - m.params.z;
        let grey = vec3(dot(c.rgb, vec3(0.2126, 0.7152, 0.0722)));
        c = vec4(mix(c.rgb, grey * 0.12, step(in.uv.y, lost)), 1.0);
        let line = saturate(1.4 - abs(in.uv.y - lost) * in.size.y);
        c = vec4(mix(c.rgb, WOUND, line * step(0.01, lost)), 1.0);
        c = mix(c, vec4(m.banner.rgb, 1.0), m.banner.a * step(0.74, in.uv.y));
        c = mix(c, vec4(OUTLINE, 1.0), saturate((d + 0.14) * unit + 0.5));
    }
    if framed {
        let left = fract(atan2(p.x, -p.y) / TAU + 1.0) <= m.params.y;
        let ring = select(TRACK, m.frame.rgb, left);
        let band = saturate(1.0 + (0.035 - abs(d + 0.055)) * unit);
        c = mix(c, vec4(ring, 1.0), band);
    }
    return vec4(c.rgb, c.a * saturate(0.5 - d * unit));
}
