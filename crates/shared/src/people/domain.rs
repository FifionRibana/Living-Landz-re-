use super::settings::*;
use super::{
    Catalogue, Character, Need, Satisfaction, Stores, Trait, happiness_after, happiness_aimed,
    leaving, table,
};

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
    pub gone: bool,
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
}

impl Domain {
    /// Hours pass, one by one. `random` gives a number from 0 to 1.
    pub fn live(&mut self, catalogue: &Catalogue, hours: u32, mut random: impl FnMut() -> f64) {
        for _ in 0..hours {
            self.live_an_hour(catalogue, &mut random);
        }
    }

    fn live_an_hour(&mut self, catalogue: &Catalogue, random: &mut impl FnMut() -> f64) {
        const DAY: f64 = 1.0 / 24.0;
        let home = &self.home;
        let here = self.notables.iter().filter(|one| !one.gone).count() as i32;
        let people = f64::from(here + self.inhabitants);
        let sum = |part: fn(Character) -> f64| {
            let there = self.notables.iter().filter(|one| !one.gone);
            f64::from(self.inhabitants) + there.map(|one| part(one.character)).sum::<f64>()
        };
        let (eaters, drinkers) = (sum(Character::appetite), sum(Character::thirst));

        // What everyone shares alike.
        let mut take = |need, people: f64, per_day: f64| {
            if people == 0.0 {
                return (1.0, 1);
            }
            let wanted = people * per_day * DAY;
            let (got, kinds) = self.stores.take(catalogue, need, wanted);
            (got / wanted, kinds)
        };
        let (ration, kinds) = take(Need::Food, eaters, FOOD_PER_DAY);
        let drinks = take(Need::Drink, drinkers, DRINKS_PER_DAY).0;
        let clothes = take(Need::Clothing, people, CLOTHES_PER_DAY).0;
        let mut shared = Satisfaction::default()
            .with(Need::Food, table(ration, kinds))
            .with(Need::Drink, WATER + (1.0 - WATER) * drinks)
            .with(Need::Clothing, RAGS + (1.0 - RAGS) * clothes)
            .with(Need::Faith, home.faith)
            .with(Need::Care, home.care)
            .with(Need::Leisure, home.leisure);
        if home.cold {
            shared.set(Need::Warmth, take(Need::Warmth, people, WOOD_PER_DAY).0);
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
        let mut feel = |one: &mut Dweller, comfort: f64| {
            one.satisfaction = shared.with(Need::Housing, comfort);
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
        let mut staying = self.notables.iter().filter(|one| !one.gone && !one.lord).count() as i32;
        for one in self.notables.iter_mut().filter(|one| !one.gone) {
            let comfort = if one.lord { best } else { lodge(1) };
            feel(one, comfort);
            if !one.lord && random() < leaving(one.unhappy_days, staying, DAY) {
                one.gone = true;
                staying -= 1;
            }
        }
        let comfort = if self.inhabitants > 0 { lodge(self.inhabitants) } else { best };
        feel(&mut self.crowd, comfort);

        // They come or go by whole persons: a tenth of someone is one chance in ten.
        let settled = self.inhabitants + staying;
        let room = home.beds.iter().map(|bed| bed.0 as i32).sum::<i32>() - settled;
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
