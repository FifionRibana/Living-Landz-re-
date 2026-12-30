// Colours of the ground, biome by biome, for the terrain and for what stands on it.

// BiomeTypeEnum IDs (from shared/types/terrain/enums.rs):
// 0=Undefined, 1=Ocean, 2=DeepOcean, 3=Desert, 4=Savanna,
// 5=Grassland, 6=TropicalSeasonalForest, 7=TropicalRainForest,
// 8=TropicalDeciduousForest, 9=TemperateRainForest, 10=Wetland,
// 11=Taiga, 12=Tundra, 13=Lake, 14=ColdDesert, 15=Ice

struct BiomePalette {
    dark: vec3<f32>,
    mid: vec3<f32>,
    light: vec3<f32>,
    accent: vec3<f32>,
    noise_scale: f32,
    detail_amount: f32,
}

fn get_biome_palette(biome_id: u32) -> BiomePalette {
    var p: BiomePalette;

    switch biome_id {
        // Desert (3)
        case 3u: {
            p.dark   = vec3<f32>(0.62, 0.52, 0.32);
            p.mid    = vec3<f32>(0.72, 0.62, 0.40);
            p.light  = vec3<f32>(0.80, 0.72, 0.48);
            p.accent = vec3<f32>(0.68, 0.58, 0.35);
            p.noise_scale = 0.6;
            p.detail_amount = 0.08;
        }
        // Savanna (4)
        case 4u: {
            p.dark   = vec3<f32>(0.38, 0.36, 0.20);
            p.mid    = vec3<f32>(0.50, 0.46, 0.26);
            p.light  = vec3<f32>(0.58, 0.52, 0.30);
            p.accent = vec3<f32>(0.44, 0.40, 0.22);
            p.noise_scale = 0.8;
            p.detail_amount = 0.15;
        }
        // Grassland (5)
        case 5u: {
            p.dark   = vec3<f32>(0.24, 0.33, 0.16);
            p.mid    = vec3<f32>(0.34, 0.40, 0.22);
            p.light  = vec3<f32>(0.42, 0.39, 0.24);
            p.accent = vec3<f32>(0.30, 0.36, 0.19);
            p.noise_scale = 1.0;
            p.detail_amount = 0.20;
        }
        // TropicalSeasonalForest (6)
        case 6u: {
            p.dark   = vec3<f32>(0.14, 0.26, 0.08);
            p.mid    = vec3<f32>(0.22, 0.36, 0.12);
            p.light  = vec3<f32>(0.32, 0.42, 0.18);
            p.accent = vec3<f32>(0.26, 0.38, 0.14);
            p.noise_scale = 1.2;
            p.detail_amount = 0.25;
        }
        // TropicalRainForest (7)
        case 7u: {
            p.dark   = vec3<f32>(0.08, 0.20, 0.06);
            p.mid    = vec3<f32>(0.14, 0.30, 0.10);
            p.light  = vec3<f32>(0.20, 0.36, 0.14);
            p.accent = vec3<f32>(0.12, 0.28, 0.08);
            p.noise_scale = 1.4;
            p.detail_amount = 0.30;
        }
        // TropicalDeciduousForest (8)
        case 8u: {
            p.dark   = vec3<f32>(0.12, 0.24, 0.10);
            p.mid    = vec3<f32>(0.20, 0.34, 0.16);
            p.light  = vec3<f32>(0.30, 0.40, 0.20);
            p.accent = vec3<f32>(0.24, 0.36, 0.14);
            p.noise_scale = 1.1;
            p.detail_amount = 0.22;
        }
        // TemperateRainForest (9)
        case 9u: {
            p.dark   = vec3<f32>(0.10, 0.22, 0.14);
            p.mid    = vec3<f32>(0.18, 0.32, 0.20);
            p.light  = vec3<f32>(0.26, 0.38, 0.24);
            p.accent = vec3<f32>(0.16, 0.28, 0.18);
            p.noise_scale = 1.3;
            p.detail_amount = 0.28;
        }
        // Wetland (10)
        case 10u: {
            p.dark   = vec3<f32>(0.10, 0.20, 0.16);
            p.mid    = vec3<f32>(0.16, 0.28, 0.22);
            p.light  = vec3<f32>(0.24, 0.34, 0.26);
            p.accent = vec3<f32>(0.14, 0.26, 0.20);
            p.noise_scale = 0.7;
            p.detail_amount = 0.18;
        }
        // Taiga (11)
        case 11u: {
            p.dark   = vec3<f32>(0.10, 0.16, 0.10);
            p.mid    = vec3<f32>(0.16, 0.22, 0.14);
            p.light  = vec3<f32>(0.22, 0.28, 0.18);
            p.accent = vec3<f32>(0.18, 0.20, 0.14);
            p.noise_scale = 0.9;
            p.detail_amount = 0.15;
        }
        // Tundra (12)
        case 12u: {
            p.dark   = vec3<f32>(0.32, 0.28, 0.22);
            p.mid    = vec3<f32>(0.40, 0.36, 0.28);
            p.light  = vec3<f32>(0.48, 0.44, 0.34);
            p.accent = vec3<f32>(0.36, 0.32, 0.26);
            p.noise_scale = 0.7;
            p.detail_amount = 0.12;
        }
        // ColdDesert (14)
        case 14u: {
            p.dark   = vec3<f32>(0.38, 0.38, 0.30);
            p.mid    = vec3<f32>(0.48, 0.46, 0.36);
            p.light  = vec3<f32>(0.56, 0.54, 0.42);
            p.accent = vec3<f32>(0.42, 0.40, 0.32);
            p.noise_scale = 0.6;
            p.detail_amount = 0.10;
        }
        // Ice (15)
        case 15u: {
            p.dark   = vec3<f32>(0.72, 0.76, 0.80);
            p.mid    = vec3<f32>(0.80, 0.84, 0.88);
            p.light  = vec3<f32>(0.88, 0.90, 0.92);
            p.accent = vec3<f32>(0.76, 0.82, 0.86);
            p.noise_scale = 0.4;
            p.detail_amount = 0.06;
        }
        // Ocean (1) / DeepOcean (2) / Lake (13) — water cells that terrain may
        // sample at the coast. Muted blues so any exposed water reads as water,
        // not the red debug fallback (the ocean/lake shaders normally cover these).
        case 1u: {
            p.dark   = vec3<f32>(0.06, 0.18, 0.30);
            p.mid    = vec3<f32>(0.10, 0.26, 0.40);
            p.light  = vec3<f32>(0.16, 0.34, 0.48);
            p.accent = vec3<f32>(0.08, 0.22, 0.36);
            p.noise_scale = 0.5;
            p.detail_amount = 0.05;
        }
        case 2u: {
            p.dark   = vec3<f32>(0.03, 0.10, 0.22);
            p.mid    = vec3<f32>(0.05, 0.15, 0.30);
            p.light  = vec3<f32>(0.08, 0.20, 0.36);
            p.accent = vec3<f32>(0.04, 0.12, 0.26);
            p.noise_scale = 0.5;
            p.detail_amount = 0.05;
        }
        case 13u: {
            p.dark   = vec3<f32>(0.12, 0.30, 0.36);
            p.mid    = vec3<f32>(0.18, 0.38, 0.44);
            p.light  = vec3<f32>(0.24, 0.44, 0.50);
            p.accent = vec3<f32>(0.15, 0.34, 0.40);
            p.noise_scale = 0.5;
            p.detail_amount = 0.05;
        }
        // Default / fallback — neutral gray-brown (blends with anything)
        default: {
            p.dark   = vec3<f32>(0.32, 0.30, 0.26);
            p.mid    = vec3<f32>(0.40, 0.37, 0.31);
            p.light  = vec3<f32>(0.48, 0.44, 0.37);
            p.accent = vec3<f32>(0.36, 0.33, 0.28);
            p.noise_scale = 0.7;
            p.detail_amount = 0.10;
        }
    }
    return p;
}

/// Share of the second biome. The server stops looking for one 16 half texels away, where
/// its raw factor is still 0.21: this brings it down to 0 there, without a visible edge.
fn biome_blend(raw: f32) -> f32 {
    let t = saturate((raw - 0.215) / 0.285);
    return 0.5 * t * t;
}

/// Plain colour of the ground, without its brush strokes.
fn biome_ground(biome_id: u32) -> vec3<f32> {
    let p = get_biome_palette(biome_id);
    return mix(p.mid, p.light, 0.5);
}
