use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

// ============ ENUMS RUST ============
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Encode, Decode, Serialize, Deserialize)]
pub enum BiomeTypeEnum {
    Undefined = 0,
    Ocean = 1,
    DeepOcean = 2,
    Desert = 3,
    Savanna = 4,
    Grassland = 5,
    TropicalSeasonalForest = 6,
    TropicalRainForest = 7,
    TropicalDeciduousForest = 8,
    TemperateRainForest = 9,
    Wetland = 10,
    Taiga = 11,
    Tundra = 12,
    Lake = 13,
    ColdDesert = 14,
    Ice = 15,
    /// Inland river channel (from Ymir `rivers.json`). Per-cell only — never
    /// written to the `id*17` biome texture (which caps at id 15); rivers are
    /// rendered by the dedicated river shader.
    River = 16,
}

impl Default for BiomeTypeEnum {
    fn default() -> Self {
        BiomeTypeEnum::DeepOcean
    }
}

impl BiomeTypeEnum {
    pub fn to_id(self) -> i16 {
        self as i16
    }

    pub fn from_id(id: i16) -> Option<Self> {
        match id {
            0 => Some(Self::Undefined),
            1 => Some(Self::Ocean),
            2 => Some(Self::DeepOcean),
            3 => Some(Self::Desert),
            4 => Some(Self::Savanna),
            5 => Some(Self::Grassland),
            6 => Some(Self::TropicalSeasonalForest),
            7 => Some(Self::TropicalRainForest),
            8 => Some(Self::TropicalDeciduousForest),
            9 => Some(Self::TemperateRainForest),
            10 => Some(Self::Wetland),
            11 => Some(Self::Taiga),
            12 => Some(Self::Tundra),
            13 => Some(Self::Lake),
            14 => Some(Self::ColdDesert),
            15 => Some(Self::Ice),
            16 => Some(Self::River),
            _ => None,
        }
    }
    
    pub fn iter() -> impl Iterator<Item = BiomeTypeEnum> {
        [
            BiomeTypeEnum::Ocean,
            BiomeTypeEnum::DeepOcean,
            BiomeTypeEnum::Desert,
            BiomeTypeEnum::Savanna,
            BiomeTypeEnum::Grassland,
            BiomeTypeEnum::TropicalSeasonalForest,
            BiomeTypeEnum::TropicalRainForest,
            BiomeTypeEnum::TropicalDeciduousForest,
            BiomeTypeEnum::TemperateRainForest,
            BiomeTypeEnum::Wetland,
            BiomeTypeEnum::Taiga,
            BiomeTypeEnum::Tundra,
            BiomeTypeEnum::Lake,
            BiomeTypeEnum::ColdDesert,
            BiomeTypeEnum::Ice,
            BiomeTypeEnum::River,
        ]
        .into_iter()
    }
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Hash, Encode, Decode)]
pub enum ShoreType {
    #[default]
    None = 0,
    /// Maritime coastline (land next to ocean)
    Shoreline = 1,
    /// Lake bank (land next to lake)
    Lakebank = 2,
    /// River bank (land next to river) — future use
    Riverbank = 3,
}

impl ShoreType {
    pub fn to_id(self) -> i16 {
        self as i16
    }

    pub fn from_id(id: i16) -> Self {
        match id {
            1 => Self::Shoreline,
            2 => Self::Lakebank,
            3 => Self::Riverbank,
            _ => Self::None,
        }
    }
}