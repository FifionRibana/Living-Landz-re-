// The fields, painted on the ground: neighbouring cells of one crop melt into one field, whose
// rows follow its street. Every point looks at its cell and at those around, never further.
//
// Lengths are in metres on the ground, colours in sRGB as in the reference.
//
// Two texels per cell, side by side, written by rendering/terrain/fields.rs:
//   0.x = field: crop * 256 + angle of the rows in degrees, 0 without a field
//   0.y = colour, 0xrrggbb
//   0.z = how much the rows show
//   0.w = metres between two rows * 1000 + 4096 * flags
//   1   = where the rows of the cell are at its centre, counted from the origin of the world:
//         x = strip, y = row, z = tufts or sheaves along the row, w = line of sheaves
#import "shaders/rendu_carte.wgsl"::{noise2d, hash21}

struct FieldParams {
    // Centre of the first cell of the texture, from the corner of the chunk, in world units.
    first: vec2<f32>,
    // Between two columns, and between two cells of a column.
    step: vec2<f32>,
    // 1 when the first column is an odd one: those are half a cell further.
    odd: f32,
    metres_per_unit: f32,
    // 0 for a chunk without any field.
    present: f32,
    _pad: f32,
}

// Same as in fields.rs.
const ROWS: u32 = 1u;     // the ground shows between the rows
const TUFTS: u32 = 2u;    // and between the plants of a row
const STRIPS: u32 = 4u;   // grass between two strips
const SHEAVES: u32 = 8u;
const ORCHARD: u32 = 16u;
const NEAR: u32 = 32u;    // a field, here or close enough to weigh here

// 66 m for the cells of 43 m of the reference; those of the game are 40.5 m wide.
const REACH: f32 = 62.163;
const STRIP: f32 = 15.0;
const AROUND: i32 = 15;
const TURN: f32 = 6.2831853;

const EARTH: vec3<f32> = vec3(127.0, 99.0, 80.0) / 255.0;
const GRASS: vec3<f32> = vec3(132.0, 151.0, 122.0) / 255.0;
const SHEAF: vec3<f32> = vec3(139.0, 122.0, 80.0) / 255.0;

fn field_ground(d: vec2<f32>, metres_per_unit: f32) -> vec2<f32> {
    return vec2(d.x - 2.0 * d.y, -d.x - 2.0 * d.y) * 0.5 * metres_per_unit;
}

/// `local`: the point, from the corner of the chunk, in world units. `noise_at`: the same on the
/// ground, from the origin of the world. `road`: metres to the edge of the nearest street.
/// `pixel`: world units per pixel.
fn paint_fields(
    below: vec3<f32>,
    cells: texture_2d<f32>,
    params: FieldParams,
    local: vec2<f32>,
    noise_at: vec2<f32>,
    road: f32,
    pixel: f32,
) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(cells)) / vec2(2, 1);
    let from_first = local - params.first;
    let column = i32(round(from_first.x / params.step.x));
    let middle = field_row(column, from_first.y, params);
    if ((u32(textureLoad(cells, vec2(2 * column, middle), 0).w) >> 12u & NEAR) == 0u) {
        return below;
    }

    // --- Whose field: the one that weighs the most, nobody's included. ---
    var keys: array<f32, 8>;
    var weights: array<f32, 8>;
    var known = 0;
    var total = 0.0;
    var cell_key: array<f32, AROUND>;
    var cell_from: array<vec2<f32>, AROUND>;
    for (var i = 0; i < AROUND; i++) {
        cell_key[i] = -1.0;
        let at = field_cell(i, column, from_first.y, params);
        if (any(at < vec2(0)) || any(at >= size)) { continue; }
        let d = field_ground(from_first - field_center(at, params), params.metres_per_unit);
        let near = 1.0 - dot(d, d) / (REACH * REACH);
        if (near <= 0.0) { continue; }
        let key = textureLoad(cells, vec2(2 * at.x, at.y), 0).x;
        let weight = near * near * near;
        cell_key[i] = key;
        cell_from[i] = d;
        total += weight;
        var k = 0;
        while (k < known && keys[k] != key) { k++; }
        if (k == 8) { continue; }
        if (k == known) {
            keys[k] = key;
            weights[k] = 0.0;
            known++;
        }
        weights[k] += weight;
    }
    var key = 0.0;
    var first = 0.0;
    var second = 0.0;
    for (var k = 0; k < known; k++) {
        if (weights[k] > first) {
            second = first;
            first = weights[k];
            key = keys[k];
        } else {
            second = max(second, weights[k]);
        }
    }
    if (key == 0.0) { return below; }

    // --- How far from its edge: uneven, and stopped by the street. ---
    var inside = min((first - second) / total * 30.0, road - 2.2);
    if (inside < 3.0) {
        let uneven = noise2d(noise_at / 3.0 + 17.0) - 0.5;
        inside = min((first - second) / total * 30.0 + uneven * 1.6, road - 2.2 + uneven);
    }
    let hem = 1.0 - saturate(1.0 - abs(inside + 0.6) / 1.3) * 0.30;
    let ground = pow(max(below, vec3(0.0)), vec3(1.0 / 2.2));
    if (inside <= 0.0) { return pow(ground * hem, vec3(2.2)); }

    // --- The stage is that of the nearest cell of the field, seen from the middle of the strip:
    // two stages part along the rows, not along the hexagons. ---
    let angle = radians(key % 256.0);
    let along = vec2(cos(angle), sin(angle));
    let across = vec2(-along.y, along.x);
    var nearest = -1;
    var shift = 0.0;
    var least = 1e9;
    for (var i = 0; i < AROUND; i++) {
        if (cell_key[i] != key) { continue; }
        if (nearest < 0) {
            let at = field_cell(i, column, from_first.y, params);
            let strip = textureLoad(cells, vec2(2 * at.x + 1, at.y), 0).x + dot(across, cell_from[i]) / STRIP;
            shift = (round(strip) - strip) * STRIP;
        }
        let d = cell_from[i] + across * shift;
        if (dot(d, d) < least) {
            least = dot(d, d);
            nearest = i;
        }
    }
    let at = field_cell(nearest, column, from_first.y, params);
    let look = textureLoad(cells, vec2(2 * at.x, at.y), 0);
    let start = textureLoad(cells, vec2(2 * at.x + 1, at.y), 0);
    let packed = u32(look.w);
    let flags = packed >> 12u;
    let color = unpack_srgb(u32(look.y));
    let patches = noise2d(noise_at / 26.0 + 31.0) * 0.6 + noise2d(noise_at / 9.0 + 47.0) * 0.4 - 0.5;

    if ((flags & ORCHARD) != 0u) {
        let grass = color * (1.0 + patches * 0.12);
        return pow(mix(ground, grass, saturate(inside)) * hem, vec3(2.2));
    }

    let s = dot(across, cell_from[nearest]);
    let t = dot(along, cell_from[nearest]);
    let spacing = f32(packed & 4095u) / 1000.0;
    // Pixels per metre, then pixels between two lines a metre apart, turned as the rows are.
    let scale = 1.0 / (params.metres_per_unit * pixel);
    let tilt = vec2(-(across.x - across.y), 2.0 * (across.x + across.y)) * 0.5;
    let apart = scale / length(tilt);
    // Rows too thin for the screen fade, or they would shimmer.
    let sharp = saturate((spacing * scale - 1.6) / 2.5) * smoothstep(2.0, 2.6, spacing * apart);
    let row = start.y + s / spacing;
    let wave = cos(row * TURN);

    var painted = color * (1.0 + patches * 0.17);
    let strip = start.x + s / STRIP;
    let shade = hash21(vec2(round(strip) % 1024.0, 7.0)) - 0.5;
    painted *= 1.0 + shade * 0.10 * smoothstep(1.5, 4.0, STRIP * apart);

    if ((flags & ROWS) != 0u) {
        let tufts = (flags & TUFTS) != 0u;
        let bare = saturate(0.5 - wave * 0.9) * sharp * select(0.5, 0.75, tufts);
        painted = mix(painted, EARTH * 0.82, bare);
        if (tufts && wave > 0.0) {
            let tuft = cos(start.z + t / (spacing * 0.8) * TURN + floor(row + 0.5) * 2.1);
            painted *= 1.0 + (0.24 * clamp(0.55 + 0.9 * tuft, 0.25, 1.0) - 0.12) * sharp;
        }
    } else {
        painted *= 1.0 + look.z * wave * sharp;
    }
    if ((flags & STRIPS) != 0u) {
        let line = saturate(1.0 - abs(strip - round(strip)) * STRIP / 0.55) * min(1.0, scale / 2.2);
        painted = mix(painted, GRASS * 0.95, 0.55 * line);
    }
    if ((flags & SHEAVES) != 0u && scale >= 2.0) {
        let v = start.w + s / 6.0;
        let u = start.z + t / 7.5 + floor(v + 0.5) * 0.37;
        let q = length(vec2((u - round(u)) * 7.5, (v - round(v)) * 6.0));
        painted = select(painted, SHEAF * (1.25 - 0.3 * q), q < 0.95);
    }
    // A little of the colour of the place, as for the trees and the walls.
    painted = mix(painted, ground, 0.16);
    return pow(max(mix(ground, painted, saturate(inside)) * hem, vec3(0.0)), vec3(2.2));
}

fn unpack_srgb(c: u32) -> vec3<f32> {
    return vec3(f32(c >> 16u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0;
}

/// Half a cell further in the odd columns.
fn field_offset(column: i32, params: FieldParams) -> f32 {
    return select(0.0, 0.5, ((column + i32(params.odd)) & 1) == 1);
}

fn field_row(column: i32, y: f32, params: FieldParams) -> i32 {
    return i32(round(y / params.step.y - field_offset(column, params)));
}

fn field_center(at: vec2<i32>, params: FieldParams) -> vec2<f32> {
    return vec2(f32(at.x), f32(at.y) + field_offset(at.x, params)) * params.step;
}

/// Five columns around the point, three cells in each: no other is within reach.
fn field_cell(i: i32, column: i32, y: f32, params: FieldParams) -> vec2<i32> {
    let there = column + i / 3 - 2;
    return vec2(there, field_row(there, y, params) + i % 3 - 1);
}
