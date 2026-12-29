// Rivers, drawn on a ribbon that follows the channel (rendering/river/ribbon.rs).
// All the painting lives in rendu_carte.wgsl; this file only plugs it into Bevy.
//
//   uv    = (s, d)  distance from the source, signed distance to the axis, in metres
//   color = (half_width, bend, rapid, tint)

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import bevy_sprite::mesh2d_view_bindings::globals
#import "shaders/rendu_carte.wgsl"::{Riviere, riviere_berge, riviere_eau, riviere_profondeur, lin, sortie}

struct RiverParams {
    metres_per_unit: f32,
    water: u32,
    _padding: vec2<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> params: RiverParams;

// Clear plain water, then mountain, peat and silt.
fn water_color(clear: vec3<f32>, mountain: vec3<f32>, peat: vec3<f32>, silt: vec3<f32>, rapid: f32, tint: f32) -> vec3<f32> {
    let c = mix(clear, mountain, rapid);
    return mix(mix(c, peat, saturate(-tint)), silt, saturate(tint));
}

struct Output {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fragment(in: VertexOutput) -> Output {
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * params.metres_per_unit;
    let river = Riviere(in.uv.x, in.uv.y, in.color.x, in.color.y, in.color.z);
    if params.water == 0u {
        return Output(sortie(riviere_berge(p, river)), in.position.z);
    }
    let rapid = in.color.z;
    let tint = in.color.w;
    let shallow = water_color(lin(136.0, 152.0, 136.0), lin(148.0, 164.0, 156.0), lin(116.0, 104.0, 84.0), lin(168.0, 160.0, 130.0), rapid, tint);
    let deep = water_color(lin(84.0, 108.0, 118.0), lin(92.0, 128.0, 140.0), lin(62.0, 54.0, 46.0), lin(146.0, 134.0, 104.0), rapid, tint);
    // Deeper water comes in front, by much less than the gap to the next layer.
    let depth = in.position.z + riviere_profondeur(p, river) * 1e-4;
    return Output(sortie(riviere_eau(p, river, globals.time, shallow, deep)), depth);
}
