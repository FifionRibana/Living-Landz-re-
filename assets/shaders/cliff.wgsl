// Cliffs, drawn on a ribbon that follows their lip (rendering/cliff/mod.rs).
// All the painting lives in rendu_carte.wgsl; this file only plugs it into Bevy.
//
//   uv    = (s, d)  distance along the lip, distance below it, in metres
//   color = (height, facing, scree, kind of rock)

#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import "shaders/rendu_carte.wgsl"::{Falaise, falaise, STRATES, COLONNES, MASSIF, lin, sortie}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> metres_per_unit: f32;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The recipes use a y axis pointing down.
    let p = vec2(in.world_position.x, -in.world_position.y) * metres_per_unit;
    let cliff = Falaise(in.uv.x, in.uv.y, in.color.x, in.color.z, in.color.y);

    // Granite and gneiss, unless the map says otherwise (ymir.RockClass).
    var kind = MASSIF;
    var tint = lin(154.0, 150.0, 144.0);
    var thickness = 3.0;
    switch u32(in.color.w + 0.5) {
        case 3u: { kind = COLONNES; tint = lin(104.0, 106.0, 108.0); }                  // basalt
        case 4u: { tint = lin(104.0, 106.0, 108.0); }                                   // andesite, tuff
        case 5u, 6u: { kind = STRATES; tint = lin(179.0, 156.0, 120.0); }               // sandstone
        case 7u: { kind = STRATES; tint = lin(216.0, 213.0, 200.0); thickness = 3.4; }  // evaporites
        default: {}
    }
    return sortie(falaise(p, cliff, kind, tint, thickness, vec4(0.0), false));
}
