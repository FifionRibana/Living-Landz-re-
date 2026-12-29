use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::rendering::ocean::materials::{OceanMaterial, OceanParams};
use crate::state::resources::WorldCache;

#[derive(Component)]
pub struct OceanEntity;

/// Crée un mesh 2D rectangulaire avec UVs correctement définis
/// Covers whole chunks: past the map edge, the uv goes over 1 and the sea of the
/// edge goes on.
fn create_ocean_mesh(map_width: f32, map_height: f32) -> Mesh {
    let chunk = shared::constants::CHUNK_SIZE;
    let width = (map_width / chunk.x).ceil() * chunk.x;
    let height = (map_height / chunk.y).ceil() * chunk.y;
    let (u, v) = (width / map_width, height / map_height);

    // Vertices du rectangle (4 coins)
    // Format: [x, y, z]
    let vertices = vec![
        [0.0, 0.0, 0.0],      // Bottom-left
        [width, 0.0, 0.0],    // Bottom-right
        [width, height, 0.0], // Top-right
        [0.0, height, 0.0],   // Top-left
    ];

    // UVs: (0,0) en bas à gauche, (1,1) au coin de la carte
    let uvs = vec![
        [0.0, 0.0], // Bottom-left
        [u, 0.0],   // Bottom-right
        [u, v],     // Top-right
        [0.0, v],   // Top-left
    ];

    // Normales (toutes pointent vers +Z)
    let normals = vec![
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
    ];

    // Indices pour 2 triangles
    let indices = vec![
        0, 1, 2, // Premier triangle
        0, 2, 3, // Deuxième triangle
    ];

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

pub fn spawn_ocean(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut ocean_materials: ResMut<Assets<OceanMaterial>>,
    mut _materials: ResMut<Assets<ColorMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<WorldCache>,
    ocean_query: Query<Entity, With<OceanEntity>>,
) {
    // Only spawn if ocean data is loaded and ocean doesn't exist yet
    if ocean_query.iter().count() > 0 {
        return;
    }

    let Some(ocean_data) = cache.get_ocean().cloned() else {
        return;
    };

    // Wait for the terrain global heightmap handle (created by create_terrain_global_textures)
    let Some(terrain_heightmap) = cache.get_terrain_global_heightmap_handle().cloned() else {
        return;
    };

    // Calculate world dimensions
    let world_width = ocean_data.world_width;
    let world_height = ocean_data.world_height;

    // Normalized sea level (Ymir: where 0 m falls in the height range; Azgaar: 0.0). Drives
    // the SDF-anchored shore + metric-depth path in the ocean shader.
    let sea_level_norm = cache
        .get_terrain_global()
        .map(|g| g.sea_level_norm)
        .unwrap_or(0.0);

    // Dans spawn_ocean, après let world_width / world_height :
    info!(
        "🌊 Spawning ocean mesh: {}x{} (texture {}x{}, world_width={}, world_height={})",
        world_width,
        world_height,
        ocean_data.width,
        ocean_data.height,
        ocean_data.world_width,
        ocean_data.world_height
    );

    let mesh = create_ocean_mesh(world_width, world_height);

    // Create SDF texture from ocean data
    let mut sdf_image = Image::new(
        Extent3d {
            width: ocean_data.width as u32,
            height: ocean_data.height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        ocean_data.sdf_values.clone(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    sdf_image.sampler = bevy::image::ImageSampler::linear();

    // Create heightmap texture from ocean data
    let mut heightmap_image = Image::new(
        Extent3d {
            width: ocean_data.width as u32,
            height: ocean_data.height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        ocean_data.heightmap_values.clone(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    heightmap_image.sampler = bevy::image::ImageSampler::linear();

    let sdf_texture = images.add(sdf_image);
    let heightmap = images.add(heightmap_image);

    // Store ocean SDF handle for terrain shader (seamless beach transition)
    cache.set_ocean_sdf_handle(sdf_texture.clone());

    commands.spawn((
        OceanEntity,
        Name::new("Ocean"),
        Mesh2d(meshes.add(mesh)),
        MeshMaterial2d(ocean_materials.add(OceanMaterial {
            heightmap,
            sdf_texture,
            terrain_heightmap,
            params: OceanParams {
                world_width,
                world_height,
                max_depth: ocean_data.max_distance,
                sea_level_norm,
                ..default()
            },
            ..default()
        })),
        Transform::from_translation(Vec3::new(0.0, 0.0, -500.0)),
    ));
}
