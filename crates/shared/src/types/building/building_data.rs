use crate::{BuildingCategoryEnum, BuildingTypeEnum, TerrainChunkId, grid::GridCell};
use super::land::Place;
use bincode::{Decode, Encode};

#[derive(Debug, Copy, Clone, Encode, Decode)]
pub struct BuildingBaseData {
    pub id: u64,
    pub category: BuildingCategoryEnum,
    /// The only truth about what it is, see `BuildingData::to_building_type`.
    pub building_type_id: i16,
    pub chunk: TerrainChunkId,
    pub cell: GridCell,
    /// Nothing for a dwelling: its houses find their places by themselves.
    pub place: Option<Place>,

    pub created_at: u64,

    pub quality: f32,
    pub durability: f32,
    pub damage: f32,
}

#[derive(Debug, Copy, Clone, Encode, Decode)]
pub struct BuildingData {
    pub base_data: BuildingBaseData,
}

impl BuildingData {
    pub fn to_building_type(&self) -> Option<BuildingTypeEnum> {
        BuildingTypeEnum::from_id(self.base_data.building_type_id)
    }
}
