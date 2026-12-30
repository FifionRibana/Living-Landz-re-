// Houses, folded by rendering/houses/fold.rs.
//
//   position.z = minus the height, so that y + z is where the ground under the vertex is
//   color      = light, linear

#import bevy_sprite::mesh2d_functions::{get_world_from_local, mesh2d_position_local_to_world, mesh2d_position_world_to_clip}
#import bevy_sprite::mesh2d_vertex_output::VertexOutput

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas_sampler: sampler;

/// The lower the ground is on the screen, the closer the point. Measured on the screen and
/// not on the map: the depth buffer has too few steps for a map of 400 km.
fn ground_depth(ground_on_screen: f32) -> f32 {
    return 0.45 - 0.03 * ground_on_screen;
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let world_from_local = get_world_from_local(in.instance_index);
    let ground = vec4(in.position.x, in.position.y + in.position.z, 0.0, 1.0);

    var out: VertexOutput;
    out.world_position = mesh2d_position_local_to_world(world_from_local, vec4(in.position.xy, 0.0, 1.0));
    out.position = mesh2d_position_world_to_clip(out.world_position);
    let ground_clip = mesh2d_position_world_to_clip(mesh2d_position_local_to_world(world_from_local, ground));
    out.position.z = ground_depth(ground_clip.y);
    out.uv = in.uv;
#ifdef VERTEX_COLORS
    out.color = in.color;
#endif
    return out;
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
