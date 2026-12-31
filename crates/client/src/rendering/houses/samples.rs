//! Twelve houses at twelve angles, as in docs/maisons/captures/1_douze_angles.png.

use bevy::prelude::*;

use shared::kit::{Front::*, Ridge::*, Roof::*, Wall::*};

use super::fold::House;

/// Pixels per metre in the capture.
pub const SCALE: f32 = 11.0;

/// Ground point shown at a pixel of the capture, before its margins.
pub fn ground(x: f32, y: f32) -> Vec2 {
    let (across, down) = (x / SCALE, y / (SCALE / 2.0));
    Vec2::new(down + across, down - across) / 2.0
}

pub fn twelve_houses() -> [House; 12] {
    let kinds = [
        (Sandstone, Slate, Home, Along, 2),
        (Limestone, Tile, Shop, Gable, 3),
        (Basalt, Tile, Workshop, Along, 2),
        (Brick, Slate, Arcade, Hipped, 4),
        (HalfTimber, Thatch, Passage, Along, 2),
        (Wood, Shingle, Shed, Gable, 1),
        (Granite, Slate, Shop, Along, 3),
        (Wood, Thatch, Home, Along, 1),
        (HalfTimber, Tile, Shop, Gable, 3),
        (Limestone, Slate, Arcade, Along, 4),
        (HalfTimber, Tile, Home, Along, 1),
        (Brick, Tile, Workshop, Hipped, 3),
    ];
    std::array::from_fn(|i| {
        let (wall, roof, front, ridge, floors) = kinds[i];
        let angle = (i as f32 * 30.0).to_radians();
        House {
            center: ground(100.0 + (i % 4) as f32 * 300.0, 190.0 + (i / 4) as f32 * 250.0),
            angle,
            width: 10.0,
            depth: 8.0,
            floors,
            wall,
            roof,
            front,
            ridge,
            street_side: if angle.cos() >= angle.sin() { 1.0 } else { -1.0 },
            dormers: if floors == 4 { 2 } else { 0 },
            sign: (front == Shop).then_some("chope"),
            snow: false,
            // Grassland.
            ground: [5.0 / 15.0, 5.0 / 15.0, 0.0],
            seed: i as i64,
        }
    })
}
