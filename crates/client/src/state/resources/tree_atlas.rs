use bevy::prelude::*;
use shared::atlas::TreeAtlas;

pub fn setup_tree_atlas(mut commands: Commands, asset_server: Res<AssetServer>) {
    let mut atlas = TreeAtlas::default();
    atlas.load();
    for name in &atlas.sprites {
        let image = asset_server.load(format!("sprites/trees/{name}.png"));
        atlas.handles.insert(name.clone(), image);
    }

    let count = atlas.handles.len();
    commands.insert_resource(atlas);
    info!("✓ Tree atlas loaded ({} variants)", count);
}
