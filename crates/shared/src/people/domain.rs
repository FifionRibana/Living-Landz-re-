use super::settings::*;
use super::{
    Catalogue, Character, Need, Satisfaction, Stores, Trait, children_to_come, happiness_after,
    happiness_aimed, leaving, table,
};
use crate::BuildingTypeEnum;

/// What a domain offers, besides its stores.
#[derive(Debug, Clone, Default)]
pub struct Home {
    /// 0 for a hamlet, 1 for a village, 2 for a town...
    pub rank: i16,
    pub cold: bool,
    /// How many beds, and their comfort from 0 to 1.
    pub beds: Vec<(u32, f64)>,
    pub faith: f64,
    pub care: f64,
    pub leisure: f64,
}

/// What a building offers besides beds: faith, care, leisure.
pub fn comforts(kind: BuildingTypeEnum) -> [f64; 3] {
    use BuildingTypeEnum::*;
    match kind {
        TempleHospice => [SHARED_PLACE, SHARED_PLACE, 0.0],
        LieuDeCulte => [OWN_PLACE, 0.0, 0.0],
        Hospice => [0.0, OWN_PLACE, 0.0],
        TaverneComptoir => [0.0, 0.0, SHARED_PLACE],
        Taverne | Theatre => [0.0, 0.0, OWN_PLACE],
        _ => [0.0; 3],
    }
}

/// Stress falls faster near these.
pub fn soothes(kind: BuildingTypeEnum) -> bool {
    use BuildingTypeEnum::*;
    matches!(kind, TempleHospice | TaverneComptoir | LieuDeCulte | Taverne | BainsPublics)
}

/// Someone, or the anonymous inhabitants taken as one.
#[derive(Debug, Clone, Default)]
pub struct Dweller {
    pub happiness: f64,
    /// Days in a row of misery.
    pub unhappy_days: f64,
    pub satisfaction: Satisfaction,
    pub settler: bool,
    pub character: Character,
    /// Works with others.
    pub in_company: bool,
    /// The lord does not leave, and has a bed whatever happens.
    pub lord: bool,
    /// Children stay with their parents, and are not counted among the last ones.
    pub child: bool,
    /// The same number for a couple and its children, who leave together. 0 for nobody else.
    pub household: i64,
    pub gone: bool,
    /// Out of the domain with rations: see `Domain::pack`.
    pub away: bool,
}

/// What was on the table: the share of what people wanted, and how many kinds of food.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meal {
    pub ration: f64,
    pub kinds: usize,
}

impl Default for Meal {
    fn default() -> Self {
        Self { ration: 1.0, kinds: 1 }
    }
}

/// The people of a domain and what they live on.
#[derive(Debug, Clone, Default)]
pub struct Domain {
    pub home: Home,
    pub stores: Stores,
    /// One by one, the lord too.
    pub notables: Vec<Dweller>,
    /// All the others at once, and how many they are.
    pub crowd: Dweller,
    pub inhabitants: i32,
    /// The last one.
    pub meal: Meal,
    /// Rations left to those who are away. Once it is empty, food is sent to them from the domain.
    pub pack: f64,
}

impl Domain {
    /// Hours pass, one by one. `random` gives a number from 0 to 1.
    pub fn live(&mut self, catalogue: &Catalogue, hours: u32, mut random: impl FnMut() -> f64) {
        for _ in 0..hours {
            self.live_an_hour(catalogue, &mut random);
        }
    }

    fn there(&self) -> impl Iterator<Item = &Dweller> {
        self.notables.iter().filter(|one| !one.gone)
    }

    /// Rations that those who are away eat in a day.
    fn packed_daily(&self) -> f64 {
        let away = self.there().filter(|one| one.away && self.pack > 0.0);
        FOOD_PER_DAY * away.map(|one| one.character.appetite()).sum::<f64>()
    }

    /// Parts that everyone together uses in a day, for the needs that use something.
    pub fn daily(&self, need: Need) -> f64 {
        let sum = |part: fn(Character) -> f64| {
            f64::from(self.inhabitants) + self.there().map(|one| part(one.character)).sum::<f64>()
        };
        match need {
            Need::Food => FOOD_PER_DAY * sum(Character::appetite) - self.packed_daily(),
            Need::Drink => DRINKS_PER_DAY * sum(Character::thirst),
            Need::Clothing => CLOTHES_PER_DAY * sum(|_| 1.0),
            Need::Warmth if self.home.cold => WOOD_PER_DAY * sum(|_| 1.0),
            _ => 0.0,
        }
    }

    fn live_an_hour(&mut self, catalogue: &Catalogue, random: &mut impl FnMut() -> f64) {
        const DAY: f64 = 1.0 / 24.0;
        let home = &self.home;
        let wanted = |need| self.daily(need) * DAY;
        let [food, drink, cloth, wood] =
            [Need::Food, Need::Drink, Need::Clothing, Need::Warmth].map(wanted);

        let from_pack = self.pack > 0.0;
        self.pack = (self.pack - self.packed_daily() * DAY).max(0.0);

        // What everyone shares alike.
        let mut take = |need, wanted: f64| {
            if wanted == 0.0 {
                return (1.0, 1);
            }
            let (got, kinds) = self.stores.take(catalogue, need, wanted);
            (got / wanted, kinds)
        };
        let (ration, kinds) = take(Need::Food, food);
        self.meal = Meal { ration, kinds };
        let drinks = take(Need::Drink, drink).0;
        let clothes = take(Need::Clothing, cloth).0;
        let mut shared = Satisfaction::default()
            .with(Need::Food, table(ration, kinds))
            .with(Need::Drink, WATER + (1.0 - WATER) * drinks)
            .with(Need::Clothing, RAGS + (1.0 - RAGS) * clothes)
            .with(Need::Faith, home.faith)
            .with(Need::Care, home.care)
            .with(Need::Leisure, home.leisure);
        if home.cold {
            shared.set(Need::Warmth, take(Need::Warmth, wood).0);
        }

        // The best beds first, to the notables; the others share the rest.
        let mut beds = home.beds.clone();
        beds.sort_by(|a, b| b.1.total_cmp(&a.1));
        let best = beds.first().map_or(0.0, |bed| bed.1);
        let mut lodge = |count: i32| {
            let (mut left, mut comfort) = (count.max(0) as u32, 0.0);
            for (free, worth) in &mut beds {
                let taken = left.min(*free);
                *free -= taken;
                left -= taken;
                comfort += f64::from(taken) * *worth;
            }
            comfort / f64::from(count.max(1))
        };
        let feel = |one: &mut Dweller, comfort: f64| {
            one.satisfaction = shared.with(Need::Housing, comfort);
            let Meal { ration, kinds } =
                if one.away && from_pack { Meal::default() } else { Meal { ration, kinds } };
            one.satisfaction.set(Need::Food, table(ration, kinds));
            if one.character.thirst() == 0.0 {
                one.satisfaction.set(Need::Drink, 1.0);
            }
            if one.character.has(Trait::Sociable) && one.in_company {
                one.satisfaction.set(Need::Leisure, home.leisure + A_FACE);
            }
            let bonus = one.character.happiness(kinds);
            let (needs, kept) = (&catalogue.needs, &one.satisfaction);
            let aimed = happiness_aimed(needs, kept, home.rank, one.settler, bonus, ration);
            one.happiness = happiness_after(one.happiness, aimed, DAY);
            one.unhappy_days =
                if one.happiness < MISERABLE { one.unhappy_days + DAY } else { 0.0 };
        };
        let grown = |all: &[Dweller]| {
            all.iter().filter(|one| !one.gone && !one.lord && !one.child).count() as i32
        };
        for one in self.notables.iter_mut().filter(|one| !one.gone) {
            let comfort = if one.lord { best } else { lodge(1) };
            feel(one, comfort);
        }
        for i in 0..self.notables.len() {
            let one = &self.notables[i];
            if one.gone || one.lord || one.child {
                continue;
            }
            let staying = grown(&self.notables);
            if random() >= leaving(one.unhappy_days, staying, DAY) {
                continue;
            }
            let home = one.household;
            let mut without = self.notables.clone();
            without[i].gone = true;
            for other in without.iter_mut().filter(|other| home != 0 && other.household == home) {
                other.gone = true;
            }
            if grown(&without) >= LAST_ONES {
                self.notables = without;
            }
        }
        let staying = self.notables.iter().filter(|one| !one.gone && !one.lord).count() as i32;
        let comfort = if self.inhabitants > 0 { lodge(self.inhabitants) } else { best };
        feel(&mut self.crowd, comfort);

        // They come or go by whole persons: a tenth of someone is one chance in ten.
        let settled = self.inhabitants + staying;
        let room = home.beds.iter().map(|bed| bed.0 as i32).sum::<i32>()
            - settled
            - children_to_come(settled, staying);
        let moved = if self.crowd.happiness >= CONTENT && room > 0 {
            let full = f64::from(settled) / f64::from(settled + room);
            (GROWTH_PER_DAY * f64::from(settled) * (1.0 - full)).max(1.0) * DAY
        } else {
            f64::from(self.inhabitants) * leaving(self.crowd.unhappy_days, settled, DAY)
        };
        let moved = moved.floor() as i32 + i32::from(random() < moved.fract());
        if self.crowd.happiness >= CONTENT {
            self.inhabitants += moved.min(room.max(0));
        } else {
            self.inhabitants -= moved.min(self.inhabitants);
        }
    }
}
