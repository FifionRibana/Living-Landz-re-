// Trees, see rendering/trees.
//
//   color.r = the two biomes of the ground under the trunk, first * 16 + second
//   color.g = their blend
//   color.b = layer of the atlas, plus 0.25 to 0.75 for the shade of the tree
//   color.a = height above the ground, in metres

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/ground_depth.wgsl"::{Vertex, standing}
#import "shaders/rendu_carte.wgsl"::accorder
#import "shaders/biomes.wgsl"::{biome_blend, biome_ground}

struct Params {
    metres_per_unit: f32,
    tint: f32,
    // 0 from very far away.
    shown: f32,
    _pad: f32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var atlas: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> params: Params;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    return standing(in);
}

// The alpha tells how many samples of the pixel are drawn (see material.rs).
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let layer = floor(in.color.b);
    let color = textureSample(atlas, atlas_sampler, in.uv, i32(layer));
    let alpha = color.a * params.shown;
    if alpha < 0.1 {
        discard;
    }
    // From 0.88 to 1.08.
    let shade = 0.88 + 0.4 * (in.color.b - layer - 0.25);
    let own = color.rgb / color.a * shade;

    let biomes = u32(in.color.r + 0.5);
    let ground = mix(biome_ground(biomes / 16u), biome_ground(biomes % 16u), biome_blend(in.color.g));
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * params.metres_per_unit;
    let tuned = accorder(own, ground, p, params.tint, 0.078);
    // The foot of the trunk melts into the grass.
    return vec4(mix(ground, tuned, smoothstep(0.0, 0.6, in.color.a)), alpha);
}
