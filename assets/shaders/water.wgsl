// Sea and lakes. All the painting lives in rendu_carte.wgsl; this file only plugs it
// into Bevy.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import bevy_sprite::mesh2d_view_bindings::globals
#import "shaders/rendu_carte.wgsl"::{TonsMer, mer, eau_lac, lin, sortie}

struct WaterParams {
    metres_per_unit: f32,
    // Where the distance to the shore stops, in metres.
    reach: f32,
    // 0 = sea of a chunk, 1 = lakes of a chunk, 2 = open sea of the whole map
    kind: u32,
    _padding: f32,
}

// Distance to the sea (r) and to the lakes (g), positive on land.
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var sdf_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var sdf_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> params: WaterParams;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * params.metres_per_unit;
    let tones = TonsMer(lin(152.0, 162.0, 142.0), lin(78.0, 116.0, 130.0), lin(58.0, 88.0, 104.0));
    if params.kind == 2u {
        if textureSampleLevel(sdf_texture, sdf_sampler, in.uv, 0.0).r > 0.5 {
            discard;
        }
        return sortie(mer(p, 1000.0, globals.time, tones, 1.0));
    }
    // The first and last points of the grid sit on the edges of the chunk.
    let points = vec2<f32>(textureDimensions(sdf_texture));
    let uv = (in.uv * (points - 1.0) + 0.5) / points;
    let d = (textureSampleLevel(sdf_texture, sdf_sampler, uv, 0.0).rg * 2.0 - 1.0) * params.reach;
    if params.kind == 1u {
        return sortie(eau_lac(p, d.y, globals.time));
    }
    return sortie(mer(p, -d.x, globals.time, tones, 1.0));
}
