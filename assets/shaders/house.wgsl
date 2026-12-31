// Houses, folded by rendering/houses/fold.rs.
//
//   color.rgb = light, linear
//   color.a   = 0 for what keeps its colours, 0.5 for the roofs and the plain faces, 1 for
//               the walls, whose lit windows keep theirs
//   normal    = the biomes of the ground under the house: the first, the second, over 15, and
//               their blend
//   tangent   = only for the sails that turn, in world units: where the vertex is from their
//               hub, along the front and up, then the ground covered by one unit along it

#import bevy_render::globals::Globals
#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/ground_depth.wgsl"::{Vertex, standing}
#import "shaders/rendu_carte.wgsl"::{accorder, vers_oklab}
#import "shaders/biomes.wgsl"::{biome_blend, biome_ground}

struct House {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) ground: vec3<f32>,
    @location(2) uv: vec2<f32>,
#ifdef VERTEX_TANGENTS
    @location(3) turning: vec4<f32>,
#endif
    @location(4) color: vec4<f32>,
}

struct Params {
    metres_per_unit: f32,
    tint: f32,
    // 0 from very far away.
    shown: f32,
    _pad: f32,
}

@group(0) @binding(1) var<uniform> globals: Globals;
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> params: Params;

// Radians a second: a turn in 12 seconds, which divides the hour after which the time starts
// again.
const TURN: f32 = 0.5235988;

@vertex
fn vertex(in: House) -> VertexOutput {
    var position = in.position;
#ifdef VERTEX_TANGENTS
    let angle = TURN * globals.time;
    let from_hub = in.turning.xy;
    let turned = from_hub * cos(angle) + vec2(-from_hub.y, from_hub.x) * sin(angle);
    let moved = turned - from_hub;
    // z is minus the height.
    position += vec3(in.turning.zw * moved.x, 0.0) + vec3(0.0, moved.y, -moved.y);
#endif
    var out = standing(Vertex(in.instance_index, position, in.uv, in.color));
    out.world_normal = in.ground;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(atlas, atlas_sampler, in.uv);
    // Fences, sails, posts and objects have holes. Not a mask material: it would not fade.
    if sampled.a < 0.5 {
        discard;
    }
    let piece = sampled.rgb;
    let own = piece * in.color.rgb;

    let ground = mix(
        biome_ground(u32(in.world_normal.x * 15.0 + 0.5)),
        biome_ground(u32(in.world_normal.y * 15.0 + 0.5)),
        biome_blend(in.world_normal.z),
    );
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * params.metres_per_unit;
    let tuned = accorder(own, ground, p, params.tint, 0.078);

    // No wall is as yellow as a lit window.
    let window = vers_oklab(piece);
    let lit = smoothstep(0.075, 0.085, window.z) * step(0.6, window.x) * step(0.75, in.color.a);
    let keeps = max(lit, step(in.color.a, 0.25));
    return vec4(mix(tuned, own, keeps), params.shown);
}
