// Cloth of the panels. All lengths in logical pixels, colors computed in sRGB.
#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Fabric {
    fabric: vec4<f32>,
    thread: vec4<f32>,
    thread_height: vec2<f32>,
    scale: f32,
    radius: f32,
}

@group(1) @binding(0) var<uniform> m: Fabric;
@group(1) @binding(1) var grain: texture_2d<f32>;
@group(1) @binding(2) var grain_sampler: sampler;

const OUTLINE = vec3(0.063, 0.094, 0.102);
const SEAM = vec3(0.953, 0.918, 0.839);
const STITCH = 5.0; // one stitch and its gap

fn rounded_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - radius;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let size = in.size / m.scale;
    let p = in.uv * size;
    let edge = rounded_box(p - size * 0.5, size * 0.5, m.radius);

    // The grain keeps the screen's scale: it never stretches with the panel.
    var c = m.fabric.rgb * textureSample(grain, grain_sampler, p / 384.0).r * 2.0;

    let top = 1.0 + m.thread_height.x;
    let bottom = size.y - 1.0 - m.thread_height.y;
    c = mix(c, vec3(1.0), 0.16 * step(top, p.y) * step(p.y, top + 1.0));

    // Seam: a dashed line 3 px inside the cloth.
    let low = vec2(4.5, top + 3.5);
    let high = vec2(size.x - 4.5, bottom - 3.5);
    let half_size = (high - low) * 0.5;
    let q = p - (low + high) * 0.5;
    let seam = abs(rounded_box(q, half_size, 2.0));
    let side = abs(q) - half_size;
    let along = select(p.x, p.y, side.x > side.y);
    let stitch = smoothstep(1.9, 1.4, abs(fract(along / STITCH) - 0.5) * STITCH);
    c = mix(c, SEAM, 0.42 * stitch * saturate(1.25 - seam));

    let thread = step(p.y, top) * step(0.5, m.thread_height.x)
        + step(bottom, p.y) * step(0.5, m.thread_height.y);
    c = mix(c, m.thread.rgb, thread);
    c = mix(c, OUTLINE, saturate(edge + 1.5));

    return vec4(to_linear(c), saturate(0.5 - edge * m.scale));
}
