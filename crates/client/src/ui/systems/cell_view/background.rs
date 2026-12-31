use bevy::prelude::*;
use shared::{BiomeTypeEnum, BuildingCategoryEnum, BuildingData, BuildingTypeEnum};

/// Get the terrain background image path based on biome
pub fn get_terrain_background_path(biome: BiomeTypeEnum) -> String {
    let picture = match biome {
        BiomeTypeEnum::River => "Lake",
        BiomeTypeEnum::DeepOcean => "Ocean",
        BiomeTypeEnum::Ice => "Icy",
        _ => return format!("ui/backgrounds/terrain_{biome:?}.jpg"),
    };
    format!("ui/backgrounds/terrain_{picture}.jpg")
}

/// The picture painted for the inside of a building, when it has one.
pub fn get_interior_path(kind: BuildingTypeEnum) -> Option<String> {
    use BuildingTypeEnum::*;
    let painted = matches!(
        kind,
        Forge | Fonderie | Verrerie | AtelierCharpentier | Ferme | Cuisine | Brasserie | Abattoir
            | Glaciere | Etable | Porcherie | Bergerie | Ecurie | Theatre | PlaceMarche
    );
    painted.then(|| format!("ui/backgrounds/building_{}.jpg", kind.to_name_lowercase()))
}

/// Get the building background image path
pub fn get_building_background_path(building: &BuildingData) -> String {
    let painted = building.to_building_type().and_then(get_interior_path);
    painted.unwrap_or_else(|| "ui/backgrounds/building_generic.png".to_string())
}

/// Get the separator image path based on building category
/// Returns (left_separator_path, right_separator_path)
pub fn get_separator_paths(building: Option<&BuildingData>) -> (String, String) {
    let separator_name = if let Some(building) = building {
        if let Some(building_type) = building.to_building_type() {
            match building_type.category() {
                // Wide separators for large buildings
                BuildingCategoryEnum::ServiceDedicated
                | BuildingCategoryEnum::ServiceCombined
                | BuildingCategoryEnum::AnimalBreeding => "ui_vertical_separator_stone_wide",
                // Thin separators for smaller buildings
                BuildingCategoryEnum::SemiSpecialized
                | BuildingCategoryEnum::Metal
                | BuildingCategoryEnum::Earth
                | BuildingCategoryEnum::Food
                | BuildingCategoryEnum::Wood
                | BuildingCategoryEnum::Textile
                | BuildingCategoryEnum::FineArtisan => "ui_vertical_separator_stone_thin",
                // Default to thin for unknown categories
                _ => "ui_vertical_separator_stone_thin",
            }
        } else {
            "ui_vertical_separator_stone_thin"
        }
    } else {
        // No building, use thin separators
        "ui_vertical_separator_stone_thin"
    };

    let path = format!("ui/{}.png", separator_name);
    (path.clone(), path)
}

/// Load the terrain background image handle
pub fn load_terrain_background(
    asset_server: &AssetServer,
    biome: BiomeTypeEnum,
) -> Handle<Image> {
    let path = get_terrain_background_path(biome);
    asset_server.load(&path)
}

/// Load the building background image handle
pub fn load_building_background(
    asset_server: &AssetServer,
    building: &BuildingData,
) -> Handle<Image> {
    let path = get_building_background_path(building);
    asset_server.load(&path)
}

/// Load separator images
pub fn load_separators(
    asset_server: &AssetServer,
    building: Option<&BuildingData>,
) -> (Handle<Image>, Handle<Image>) {
    let (left_path, right_path) = get_separator_paths(building);
    (asset_server.load(&left_path), asset_server.load(&right_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_terrain_background_path() {
        let path = get_terrain_background_path(BiomeTypeEnum::Grassland);
        assert_eq!(path, "ui/backgrounds/terrain_Grassland.jpg");
    }

    #[test]
    fn every_building_has_its_pictures() {
        let mut atlas = shared::atlas::BuildingAtlas::default();
        atlas.load();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for kind in BuildingTypeEnum::iter().filter(|kind| kind.is_buildable()) {
            if let Some(path) = get_interior_path(kind) {
                assert!(assets.join(&path).exists(), "{path}");
            }
            // The hut is drawn from the kit, without a picture.
            let pictures = atlas.get_variations(kind).unwrap_or_default();
            assert!(!pictures.is_empty() || kind == BuildingTypeEnum::HuttePalierI, "{kind:?}");
            for name in pictures {
                let path = assets.join(format!("sprites/buildings/{name}.png"));
                assert!(path.exists(), "{path:?}");
            }
        }
    }

    #[test]
    fn test_separator_paths_no_building() {
        let (left, right) = get_separator_paths(None);
        assert_eq!(left, "ui/ui_vertical_separator_stone_thin.png");
        assert_eq!(right, "ui/ui_vertical_separator_stone_thin.png");
    }
}
