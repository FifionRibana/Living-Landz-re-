//! Where a new lord is born: by the sea, on land large enough to settle.

use bevy::math::Vec2;
use hexx::HexLayout;
use rand::Rng;
use shared::BiomeTypeEnum;
use shared::grid::GridCell;

use super::resources::WorldGlobalState;

/// Random places tried before giving up. About one in two thousand fits on a Ymir map.
const TRIES: usize = 500_000;
/// Distance, in metres, at which there must still be land around.
const LAND_AROUND: f32 = 1000.0;

#[derive(Clone, Copy, PartialEq)]
enum Ground {
    Land,
    Sea,
    FreshWater,
}

/// A cell of the coast, drawn at random. None on a map without one.
pub fn random_coast(world: &WorldGlobalState, layout: &HexLayout) -> Option<GridCell> {
    find_coast(world.map_size, layout, |pos| ground(world, pos))
}

fn ground(world: &WorldGlobalState, pos: Vec2) -> Ground {
    let land = world
        .effective_binary
        .as_ref()
        .unwrap_or(&world.source_binary_flipped);
    let at = |width: u32, height: u32| {
        let p = pos / world.map_size * Vec2::new(width as f32, height as f32);
        let inside = p.x >= 0.0 && p.y >= 0.0 && p.x < width as f32 && p.y < height as f32;
        inside.then_some((p.x as u32, p.y as u32))
    };
    let Some((x, y)) = at(land.width(), land.height()) else {
        return Ground::Sea;
    };
    if let Some(ids) = &world.ymir_biome_ids {
        use BiomeTypeEnum::*;
        let id = ids[y as usize * land.width() as usize + x as usize];
        return match BiomeTypeEnum::from_id(id as i16) {
            Some(Ocean | DeepOcean) => Ground::Sea,
            Some(Lake | River) => Ground::FreshWater,
            _ => Ground::Land,
        };
    }
    let lakes = &world.source_lake_flipped;
    if at(lakes.width(), lakes.height()).is_some_and(|(x, y)| lakes.get_pixel(x, y)[0] > 30) {
        Ground::FreshWater
    } else if land.get_pixel(x, y)[0] > 128 {
        Ground::Land
    } else {
        Ground::Sea
    }
}

fn find_coast(size: Vec2, layout: &HexLayout, ground: impl Fn(Vec2) -> Ground) -> Option<GridCell> {
    let mut rng = rand::rng();
    let is_land = |pos: Vec2| ground(pos) == Ground::Land;
    (0..TRIES)
        .map(|_| layout.world_pos_to_hex(size * Vec2::new(rng.random(), rng.random())))
        .find(|hex| {
            let center = layout.hex_to_world_pos(*hex);
            let around = hex.all_neighbors().map(|n| layout.hex_to_world_pos(n));
            is_land(center)
                && around.iter().any(|pos| ground(*pos) == Ground::Sea)
                // Mostly dry, or the cell counts as water.
                && around
                    .iter()
                    .filter(|pos| is_land(center.midpoint(**pos)))
                    .count()
                    >= 4
                && (0..12)
                    .filter(|i| {
                        let way = Vec2::from_angle(*i as f32 * std::f32::consts::TAU / 12.0);
                        is_land(center + way * LAND_AROUND)
                    })
                    .count()
                    >= 4
        })
        .map(|hex| GridCell::from_hex(&hex))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lord_is_born_by_the_sea() {
        let layout = HexLayout::flat().with_hex_size(50.0);
        // Land to the east of x = 5000, with a lake inside.
        let ground = |pos: Vec2| {
            if pos.x < 5000.0 {
                Ground::Sea
            } else if pos.distance(Vec2::new(8000.0, 5000.0)) < 500.0 {
                Ground::FreshWater
            } else {
                Ground::Land
            }
        };
        let size = Vec2::splat(10_000.0);
        let cell = find_coast(size, &layout, ground).unwrap();
        let x = layout.hex_to_world_pos(cell.to_hex()).x;
        assert!((5000.0..5100.0).contains(&x), "born at x = {x}");
        assert!(find_coast(size, &layout, |_| Ground::Land).is_none());
    }
}
