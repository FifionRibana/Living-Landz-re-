// The shadows of the houses, flat on the ground. All of them have exactly this depth and
// the material refuses what is not closer: where two shadows cross, only one is drawn.

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> color: vec4<f32>;

struct Output {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fragment() -> Output {
    return Output(color, 0.35);
}
