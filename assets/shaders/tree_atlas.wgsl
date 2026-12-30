#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/rendu_carte.wgsl"::accorder
#import "shaders/ground_depth.wgsl"::{Vertex, standing}
#import "shaders/biomes.wgsl"::{biome_blend, biome_ground}

//   color = (biome id / 15, second biome id / 15, blend of the two, height in the image,
//   or 1 for the buildings, whose foot doesn't melt)

struct Params {
    metres_per_unit: f32,
    tint: f32,
    cutoff: f32,
}

@group(2) @binding(0) var base_texture: texture_2d<f32>;
@group(2) @binding(1) var base_sampler: sampler;
@group(2) @binding(2) var<uniform> params: Params;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    return standing(in);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let color = textureSample(base_texture, base_sampler, in.uv);

    if color.a < params.cutoff {
        discard;
    }

    let ground = mix(
        biome_ground(u32(in.color.r * 15.0 + 0.5)),
        biome_ground(u32(in.color.g * 15.0 + 0.5)),
        biome_blend(in.color.b),
    );
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * params.metres_per_unit;
    let tuned = accorder(color.rgb, ground, p, params.tint, 0.078);
    // The foot of the trunk, just above the middle of the atlas cell, melts into the grass.
    return vec4(mix(ground, tuned, smoothstep(0.52, 0.54, in.color.a)), color.a);
}
