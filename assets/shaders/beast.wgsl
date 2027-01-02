// The animals, see rendering/beasts. color.a fades a herd that comes in sight or leaves it.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/ground_depth.wgsl"::{Vertex, standing}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas_sampler: sampler;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    return standing(in);
}

// The alpha tells how many samples of the pixel are drawn (see material.rs).
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let color = textureSample(atlas, atlas_sampler, in.uv);
    let alpha = color.a * in.color.a;
    if alpha < 0.1 {
        discard;
    }
    return vec4(color.rgb / color.a, alpha);
}
