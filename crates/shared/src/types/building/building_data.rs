use super::kit::{BUILDINGS, Piece, Roof, Wall};
use super::land::Place;
use crate::{BuildingCategoryEnum, BuildingTypeEnum, TerrainChunkId, grid::GridCell};
use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct BuildingBaseData {
    pub id: u64,
    pub category: BuildingCategoryEnum,
    /// The only truth about what it is, see `BuildingData::to_building_type`.
    pub building_type_id: i16,
    pub chunk: TerrainChunkId,
    pub cell: GridCell,
    /// Nothing for a dwelling: its houses find their places by themselves.
    pub place: Option<Place>,
    /// The sizes built so far, the last one maybe under way. Nothing for a dwelling.
    pub tiers: [Option<Tier>; 3],
    /// Someone crafts, harvests or learns there now.
    pub worked: bool,

    pub created_at: u64,

    pub quality: f32,
    /// From 100 to 0, when it closes: see `goods::building_level`.
    pub condition: f32,
    /// Pieces fallen since it closed, the last built first.
    pub lost: u16,
}

/// One size of a building. The next one adds its pieces and changes nothing here.
#[derive(Debug, Copy, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct Tier {
    pub wall: Wall,
    pub roof: Roof,
    /// When its site started and will end, in seconds. Nothing once it is finished.
    pub site: Option<[u64; 2]>,
}

impl Tier {
    /// With the materials of all the buildings of this kind: the player can't choose yet, the
    /// stock knows only "wood" and "stone".
    pub fn new(kind: BuildingTypeEnum, site: Option<[u64; 2]>) -> Self {
        let public = BUILDINGS.get(&kind).is_some_and(|b| b.manner == super::kit::Manner::Public);
        let wall = if public { Wall::Sandstone } else { Wall::HalfTimber };
        Tier { wall, roof: Roof::Tile, site }
    }

    /// From 0 to 1.
    pub fn progress(&self, now: u64) -> f32 {
        let Some([start, end]) = self.site else { return 1.0 };
        let length = end.saturating_sub(start).max(1) as f32;
        (now.saturating_sub(start) as f32 / length).min(1.0)
    }
}

/// Level of a dwelling, from 1 to 12, or nothing for the other buildings.
pub fn dwelling_level(building_type_id: i16) -> Option<usize> {
    let (tier, step) = ((building_type_id - 1310) / 10, (building_type_id - 1310) % 10);
    (building_type_id >= 1310 && tier < 4 && step < 3).then(|| (tier * 3 + step + 1) as usize)
}

/// What the houses of a level are made with.
pub fn dwelling_materials(level: usize) -> (Wall, Roof) {
    match level {
        ..=3 => (Wall::Wood, Roof::Thatch),
        4..=6 => (Wall::HalfTimber, Roof::Tile),
        7..=9 => (Wall::Sandstone, Roof::Tile),
        _ => (Wall::Limestone, Roof::Slate),
    }
}

/// What a site stopped now gives back out of a `quantity` of a material: it uses them little by
/// little from its start to its end, in seconds. One that is begun is lost.
pub fn left_over(quantity: i32, [start, end]: [u64; 2], now: u64) -> i32 {
    let length = end.saturating_sub(start).max(1);
    let left = end.saturating_sub(now).min(length);
    (quantity.max(0) as u64 * left / length) as i32
}

/// The pieces of a size that stand, and what they are made with.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Stage {
    pub wall: Wall,
    pub roof: Roof,
    pub pieces: &'static [Piece],
    /// Finished, and people work there: its fires smoke and its sails turn.
    pub worked: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Encode, Decode, Serialize, Deserialize)]
pub struct BuildingData {
    pub base_data: BuildingBaseData,
}

impl BuildingData {
    pub fn to_building_type(&self) -> Option<BuildingTypeEnum> {
        BuildingTypeEnum::from_id(self.base_data.building_type_id)
    }

    /// What it is once it can be used: nothing for a building that is not finished.
    pub fn in_use(&self) -> Option<BuildingTypeEnum> {
        self.to_building_type().filter(|_| self.base_data.tiers[0].is_none_or(|t| t.site.is_none()))
    }

    /// The size that people work in, from 1 to 3; 0 while the first one is not finished.
    pub fn size(&self) -> u8 {
        let tiers = self.base_data.tiers.iter().flatten();
        tiers.filter(|tier| tier.site.is_none()).count() as u8
    }

    /// How many works it takes at once: as many again for each size.
    pub fn production_lines(&self) -> usize {
        let lines = self.in_use().map_or(0, |kind| kind.production_lines());
        lines as usize * usize::from(self.size().max(1))
    }

    /// What it is made with, as far as its wear goes.
    pub fn materials(&self) -> (Wall, Roof) {
        let id = self.base_data.building_type_id;
        match (self.base_data.tiers[0], self.to_building_type()) {
            (Some(tier), _) => (tier.wall, tier.roof),
            (None, Some(kind)) if kind != BuildingTypeEnum::Campement && dwelling_level(id).is_none() => {
                let tier = Tier::new(kind, None);
                (tier.wall, tier.roof)
            }
            _ => dwelling_materials(dwelling_level(id).unwrap_or(1)),
        }
    }

    /// The size under way.
    pub fn site(&self) -> Option<&Tier> {
        self.base_data.tiers.iter().flatten().find(|tier| tier.site.is_some())
    }

    /// The size it can grow to: the one after, if the cell has room for it and no site is open.
    pub fn next_size(&self) -> Option<u8> {
        let next = self.size() + 1;
        let place = self.base_data.place?;
        (self.site().is_none() && next > 1 && next <= place.largest).then_some(next)
    }

    /// What stands at a moment: a site puts up its pieces in the order of the file. A ruin loses
    /// them the other way round, but for the very first one.
    pub fn stages(&self, now: u64) -> Vec<Stage> {
        let base = &self.base_data;
        let building = self.to_building_type().and_then(|kind| BUILDINGS.get(&kind));
        let (Some(building), Some(place)) = (building, base.place) else { return vec![] };
        let sizes: &'static [Vec<Piece>] = &building.sizes;
        let stage = |(tier, size): (&Tier, &'static Vec<Piece>)| {
            let pieces: &[Piece] = match place.largest {
                0 => std::slice::from_ref(&building.alone),
                _ => size,
            };
            let up = (pieces.len() as f32 * tier.progress(now)) as usize;
            let up = up.max(1).min(pieces.len());
            let worked = base.worked && self.in_use().is_some() && tier.site.is_none();
            Stage { wall: tier.wall, roof: tier.roof, pieces: &pieces[..up], worked }
        };
        let mut stages: Vec<Stage> = base.tiers.iter().flatten().zip(sizes).map(stage).collect();
        let mut lost = usize::from(base.lost);
        for (i, stage) in stages.iter_mut().enumerate().rev() {
            let falls = lost.min(stage.pieces.len() - usize::from(i == 0));
            stage.pieces = &stage.pieces[..stage.pieces.len() - falls];
            lost -= falls;
        }
        stages.retain(|stage| !stage.pieces.is_empty());
        stages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIND: BuildingTypeEnum = BuildingTypeEnum::Forge;

    fn forge(largest: u8, tiers: [Option<Tier>; 3]) -> BuildingData {
        let place = Place { x: 0.0, y: 0.0, angle: 0.0, side: 1, largest };
        let base_data = BuildingBaseData {
            id: 1,
            category: KIND.category(),
            building_type_id: KIND.to_id(),
            chunk: TerrainChunkId { x: 0, y: 0 },
            cell: GridCell { q: 0, r: 0 },
            place: Some(place),
            tiers,
            worked: false,
            created_at: 0,
            quality: 50.0,
            condition: 100.0,
            lost: 0,
        };
        BuildingData { base_data }
    }

    #[test]
    fn a_site_puts_up_its_pieces_one_after_the_other() {
        let site = Some(Tier::new(KIND, Some([1000, 2000])));
        let done = Some(Tier::new(KIND, None));
        let sizes = &BUILDINGS[&KIND].sizes;
        // As `pieces` in docs/batiments/reference: max(1, int(len * progress)).
        let first = forge(3, [site, None, None]);
        for (now, progress) in [(900, 0.0), (1150, 0.15), (1400, 0.4), (1850, 0.85), (2500, 1.0)] {
            let up = ((sizes[0].len() as f32 * progress) as usize).max(1);
            let stages = first.stages(now);
            assert_eq!(stages.len(), 1);
            assert_eq!(stages[0].pieces, &sizes[0][..up], "{progress}");
        }
        assert_eq!((first.size(), first.in_use(), first.next_size()), (0, None, None));

        // Growing leaves what is there as it was.
        let second = forge(3, [done, site, None]);
        let stages = second.stages(1000);
        assert_eq!(stages[0].pieces, &sizes[0][..]);
        assert_eq!(stages[1].pieces, &sizes[1][..1]);
        assert_eq!((second.size(), second.in_use(), second.next_size()), (1, Some(KIND), None));
    }

    #[test]
    fn a_site_is_still_while_people_work_beside_it() {
        let (done, site) = (Some(Tier::new(KIND, None)), Some(Tier::new(KIND, Some([1000, 2000]))));
        let mut forge = forge(3, [done, site, None]);
        let worked = |forge: &BuildingData| forge.stages(1500).iter().map(|s| s.worked).collect::<Vec<_>>();
        assert_eq!(worked(&forge), [false, false]);
        forge.base_data.worked = true;
        assert_eq!(worked(&forge), [true, false]);
        forge.base_data.tiers = [site, None, None];
        assert_eq!(worked(&forge), [false]);
    }

    #[test]
    fn a_ruin_loses_its_pieces_the_last_built_first() {
        let done = Some(Tier::new(KIND, None));
        let sizes = &BUILDINGS[&KIND].sizes;
        let mut forge = forge(3, [done, done, None]);
        let mut standing = |lost: usize| {
            forge.base_data.lost = lost as u16;
            forge.stages(0).iter().map(|stage| stage.pieces.len()).collect::<Vec<_>>()
        };
        let (first, second) = (sizes[0].len(), sizes[1].len());
        assert_eq!(standing(1), if second > 1 { vec![first, second - 1] } else { vec![first] });
        assert_eq!(standing(second), [first]);
        assert_eq!(standing(second + 1), [first - 1]);
        assert_eq!(standing(500), [1]);
    }

    #[test]
    fn a_stopped_site_gives_back_what_it_has_not_used() {
        let left = |now| left_over(10, [1000, 2000], now);
        assert_eq!([900, 1000, 1001, 1500, 1550, 1999, 2000, 3000].map(left), [10, 10, 9, 5, 4, 0, 0, 0]);
        assert_eq!(left_over(10, [1000, 1000], 1000), 0);
    }

    #[test]
    fn a_building_grows_as_far_as_its_cell_allows() {
        let done = Some(Tier::new(KIND, None));
        assert_eq!(forge(3, [done, None, None]).next_size(), Some(2));
        assert_eq!(forge(2, [done, done, None]).next_size(), None);
        assert_eq!(forge(3, [done, done, done]).next_size(), None);
        let alone = forge(0, [done, None, None]);
        assert_eq!(alone.next_size(), None);
        assert_eq!(alone.stages(0)[0].pieces.len(), 1);
    }
}
