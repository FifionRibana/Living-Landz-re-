use std::sync::LazyLock;

use bevy::math::Vec2;
use serde::Deserialize;

use super::WILDLIFE;
use super::settings::FILE;

/// What the client needs to draw an animal, wild or of the farm.
#[derive(Debug, Deserialize)]
pub struct Look {
    /// That of its [`Species`](super::Species), if it is wild.
    pub id: Option<i16>,
    pub slug: String,
    pub draw: Draw,
}

#[derive(Debug, Deserialize)]
pub struct Draw {
    /// In metres.
    pub len: f32,
}

pub static LOOKS: LazyLock<Vec<Look>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct File {
        wild: Vec<Look>,
        farm: Vec<Look>,
    }
    let File { mut wild, farm } = serde_json::from_str(FILE).unwrap();
    wild.extend(farm);
    wild
});

/// Of a wild animal.
pub fn look(species: i16) -> Option<&'static Look> {
    LOOKS.iter().find(|look| look.id == Some(species))
}

impl Look {
    /// Where the animals of a herd stand around it, in metres on the ground, the first one first.
    /// `heading` is where they walk. The same `draw`, from 0 to 1, gives the same places.
    pub fn place(&self, count: u16, heading: f32, mut draw: impl FnMut() -> f32) -> Vec<Vec2> {
        let drawn = usize::from(count).min(WILDLIFE.max_drawn);
        let (n, len) = (drawn as f32, self.draw.len);
        let forward = Vec2::from_angle(heading);
        (0..drawn)
            .map(|i| {
                let place = match self.slug.as_str() {
                    // In a fan behind the first.
                    "wolf" => {
                        let rank = i.div_ceil(2) as f32 * if i % 2 == 1 { 1.0 } else { -1.0 };
                        Vec2::new(-rank.abs() * 3.2 - draw() * 1.5, rank * 4.2 + (draw() - 0.5) * 2.0)
                    }
                    // In a long band.
                    "reindeer" => Vec2::new((draw() - 0.5) * n * 1.05, (draw() - 0.5) * (9.0 + n * 0.18)),
                    slug => {
                        let apart = if slug == "sheep" { 1.7 } else { 3.1 };
                        let far = (i as f32 + 0.5).sqrt() * len * apart;
                        let round = Vec2::from_angle(i as f32 * 2.39996 + draw() * 0.7) * far;
                        round + Vec2::new(draw() - 0.5, draw() - 0.5) * len
                    }
                };
                forward.rotate(place)
            })
            .collect()
    }
}
