// The depth of all that stands on the map: trees, houses, buildings.
//
// Such a mesh gives, in position.z, how far the ground under the vertex is: y + z is the
// foot. The lower the foot is on the screen, the closer the point. It is measured on the
// screen and not on the map: the depth buffer has too few steps for a map of 400 km.

#import bevy_sprite::mesh2d_functions::{get_world_from_local, mesh2d_position_local_to_world, mesh2d_position_world_to_clip}
#import bevy_sprite::mesh2d_vertex_output::VertexOutput

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
}

// Above the shadows (0.35) and the water, under what has a depth of 0 or more in Bevy (0.5).
fn standing(in: Vertex) -> VertexOutput {
    let world_from_local = get_world_from_local(in.instance_index);
    let foot = vec4(in.position.x, in.position.y + in.position.z, 0.0, 1.0);

    var out: VertexOutput;
    out.world_position = mesh2d_position_local_to_world(world_from_local, vec4(in.position.xy, 0.0, 1.0));
    out.position = mesh2d_position_world_to_clip(out.world_position);
    let foot_clip = mesh2d_position_world_to_clip(mesh2d_position_local_to_world(world_from_local, foot));
    out.position.z = 0.44 - 0.02 * foot_clip.y;
    out.uv = in.uv;
#ifdef VERTEX_COLORS
    out.color = in.color;
#endif
    return out;
}
