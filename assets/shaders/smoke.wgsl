// The smoke of the buildings where people work: puffs that rise one after the other, swell
// and go with the wind.
//
//   uv        = metres on the screen from where it comes out, to the right and up
//   color.x   = how far its first puff is, from 0 to 1

#import bevy_render::globals::Globals
#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/ground_depth.wgsl"::{Vertex, standing}
#import "shaders/rendu_carte.wgsl"::lin

struct Params {
    // 0 from very far away.
    shown: f32,
    _pad: vec3<f32>,
}

@group(0) @binding(1) var<uniform> globals: Globals;
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> params: Params;

const PUFFS: i32 = 7;
// Seconds that a puff lives. Divides the hour after which the time starts again.
const LIFE: f32 = 6.0;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    return standing(in);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    var clear = 1.0;
    for (var i = 0; i < PUFFS; i++) {
        let t = fract(f32(i) / f32(PUFFS) + globals.time / LIFE + in.color.x);
        let from_puff = distance(in.uv, vec2(2.6 * t * t, 4.4 * t));
        let radius = 0.35 + 0.75 * t;
        let there = 1.0 - smoothstep(radius - 0.45, radius + 0.45, from_puff);
        clear *= 1.0 - there * smoothstep(0.0, 0.1, t) * (1.0 - smoothstep(0.6, 1.0, t));
    }
    // 0.42 in the reference, which blends sRGB colours.
    return vec4(lin(228.0, 226.0, 222.0), 0.32 * (1.0 - clear) * params.shown);
}
