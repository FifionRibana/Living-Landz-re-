// The yards of the buildings: beaten earth or paving, flat, with an uneven edge.
//
//   uv        = metres from the middle of the yard
//   color.xy  = half its width and half its depth, in metres
//   color.z   = 0 beaten earth, 1 paving

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/rendu_carte.wgsl"::{lin, noise2d}

struct Params {
    metres_per_unit: f32,
    // 0 from very far away.
    shown: f32,
    _pad: vec2<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> params: Params;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * params.metres_per_unit;
    let grain = noise2d(p / 0.8);
    let inside = in.color.xy - abs(in.uv);
    let edge = smoothstep(-1.2, 1.2, min(inside.x, inside.y));
    let there = saturate((edge + (grain - 0.5) * 0.5 - 0.42) * 5.0);
    let ground = mix(lin(186.0, 172.0, 148.0), lin(178.0, 176.0, 168.0), in.color.z);
    return vec4(ground * (0.94 + 0.1 * grain), 0.85 * there * params.shown);
}
