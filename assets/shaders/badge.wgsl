// A herd from far away: a disc, then the animal in it. See rendering/beasts.
//
//   color.rg = from the middle of the disc, its edge at 1
//   color.b  = 1 on the disc, 0 on the animal
//   color.a  = how much it is shown

#import bevy_sprite::mesh2d_vertex_output::VertexOutput

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas_sampler: sampler;

// The parchment and the outline of the interface.
const PARCHMENT: vec3<f32> = vec3(0.896, 0.823, 0.672);
const OUTLINE: vec3<f32> = vec3(0.005, 0.009, 0.010);

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let animal = textureSample(atlas, atlas_sampler, in.uv);
    if in.color.b < 0.5 {
        return vec4(animal.rgb / max(animal.a, 0.001), animal.a * in.color.a);
    }
    let away = length(in.color.rg);
    let edge = fwidth(away);
    let color = mix(PARCHMENT, OUTLINE, smoothstep(0.88 - edge, 0.88, away));
    return vec4(color, (1.0 - smoothstep(1.0 - edge, 1.0, away)) * in.color.a);
}
