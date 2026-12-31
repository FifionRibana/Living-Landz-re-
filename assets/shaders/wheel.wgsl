// The wheel of skills: eight sectors of three rings, and four quarters around the portrait.
#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Wheel {
    // Color of each piece, and how wide its golden edge is.
    pieces: array<vec4<f32>, 28>,
}

@group(1) @binding(0) var<uniform> m: Wheel;

const TAU = 6.2831853;
const OUTLINE = vec3(0.0052, 0.0091, 0.0103);
const GOLD = vec3(0.8879, 0.5333, 0.0762);
// Radii for a wheel of radius 1, as in `widgets/wheel.rs`.
const HUB = 0.19;
const RING = 0.2025;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let unit = in.size.x * 0.5; // physical pixels
    let p = (in.uv - 0.5) * 2.0;
    let r = length(p);
    // Bigger wheels have thicker lines.
    let line = max(unit * 0.0065, 0.7);
    let outside = saturate((r - 1.0) * unit + 0.5);

    // Turns, clockwise from the top.
    let turn = fract(atan2(p.x, -p.y) / TAU + 1.0);
    let ring = floor((r - HUB) / RING);
    var sectors = 8.0;
    if ring < 1.0 { sectors = 4.0; }
    let place = turn * sectors + 0.5;
    let sector = floor(fract(place / sectors) * sectors);
    var piece = u32(sector * 3.0 + ring - 1.0);
    if ring < 1.0 { piece = 24u + u32(sector); }

    // Distance to the nearest side of the piece, in pixels.
    let along = abs(fract(place) - 0.5);
    let to_side = r * sin((0.5 - along) / sectors * TAU);
    let from_hub = (r - HUB) / RING;
    let to_ring = min(fract(from_hub), 1.0 - fract(from_hub)) * RING;
    let inside = min(to_side, to_ring) * unit;

    let in_hub = r < HUB || ring > 3.0;
    var c = OUTLINE;
    if !in_hub {
        let look = m.pieces[min(piece, 27u)];
        let edge = look.a * unit / 297.0;
        c = mix(look.rgb, GOLD, saturate(edge + line - inside + 0.5) * step(0.01, edge));
        c = mix(OUTLINE, c, saturate(inside - line + 0.5));
    }
    return vec4(c, 1.0 - outside);
}
