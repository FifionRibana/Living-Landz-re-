use std::collections::HashMap;

use bevy::prelude::*;

use crate::TreeAge;

#[derive(Default, Resource)]
pub struct TreeAtlas {
    /// Names of the drawings, by age then variation
    pub sprites: Vec<String>,
    /// variant name → image handle (individual sprites before packing)
    pub handles: HashMap<String, Handle<Image>>,

    /// variant name → atlas index (after packing)
    pub variants: HashMap<String, usize>,
    /// Packed atlas image handle
    pub atlas_image: Option<Handle<Image>>,
    /// Atlas layout handle
    pub atlas_layout: Option<Handle<TextureAtlasLayout>>,
    /// Atlas grid dimensions
    pub atlas_cols: u32,
    pub atlas_rows: u32,
    pub sprite_size: u32,
}

impl TreeAtlas {
    /// The three cedars of each age, drawn for every species until the atlas of the trees.
    pub fn load(&mut self) {
        self.sprites = TreeAge::iter()
            .flat_map(|age| (1..=3).map(move |v| format!("cedar_{}_{v:02}", age.to_name())))
            .collect();
    }

    /// Get atlas UV rect for a variant (returns (u_min, v_min, u_max, v_max))
    pub fn get_atlas_uvs(&self, variant_name: &str) -> Option<[f32; 4]> {
        let idx = self.variants.get(variant_name)?;
        let col = (*idx as u32) % self.atlas_cols;
        let row = (*idx as u32) / self.atlas_cols;
        let atlas_w = (self.atlas_cols * self.sprite_size) as f32;
        let atlas_h = (self.atlas_rows * self.sprite_size) as f32;
        let u_min = (col * self.sprite_size) as f32 / atlas_w;
        let v_min = (row * self.sprite_size) as f32 / atlas_h;
        let u_max = ((col + 1) * self.sprite_size) as f32 / atlas_w;
        let v_max = ((row + 1) * self.sprite_size) as f32 / atlas_h;
        Some([u_min, v_min, u_max, v_max])
    }

    /// Fast lookup: (age_index, variation) → atlas_index
    pub fn get_atlas_index_fast(&self, age_idx: usize, variation: i32) -> Option<usize> {
        // Layout: 3 variations per age, ages in order
        // index = age_idx * 3 + (variation - 1)
        let idx = age_idx * 3 + (variation as usize - 1);
        if idx < self.variants.len() {
            Some(idx)
        } else {
            None
        }
    }

    /// Fast UV lookup by index
    pub fn get_atlas_uvs_by_index(&self, idx: usize) -> Option<[f32; 4]> {
        if idx >= self.variants.len() { return None; }
        let col = (idx as u32) % self.atlas_cols;
        let row = (idx as u32) / self.atlas_cols;
        let atlas_w = (self.atlas_cols * self.sprite_size) as f32;
        let atlas_h = (self.atlas_rows * self.sprite_size) as f32;
        Some([
            (col * self.sprite_size) as f32 / atlas_w,
            (row * self.sprite_size) as f32 / atlas_h,
            ((col + 1) * self.sprite_size) as f32 / atlas_w,
            ((row + 1) * self.sprite_size) as f32 / atlas_h,
        ])
    }
}