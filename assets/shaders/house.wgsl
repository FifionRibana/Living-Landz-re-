// Houses, folded by rendering/houses/fold.rs. color = light, linear.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/ground_depth.wgsl"::{Vertex, standing}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas_sampler: sampler;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    return standing(in);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let piece = textureSample(atlas, atlas_sampler, in.uv).rgb;
#ifdef VERTEX_COLORS
    return vec4(piece * in.color.rgb, 1.0);
#else
    return vec4(piece, 1.0);
#endif
}
