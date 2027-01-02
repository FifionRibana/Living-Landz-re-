use super::settings::{SUMMER, WOLF};
use super::{Active, Avoided, Diet, Herd, Mood, Species, Temper, WILDLIFE};
use crate::grid::GridCell;
use crate::voronoi::hex_distance;

/// What a herd finds on a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Forest,
    Meadow,
    GreenField,
    RipeField,
    /// A bare field: nothing to eat.
    Bare,
    Orchard,
    /// Too young to bear fruit.
    YoungOrchard,
    Pasture,
    Coop,
    Hives,
    /// Houses: no animal goes there.
    Village,
    Water,
}

impl Ground {
    pub fn is_open(self) -> bool {
        !matches!(self, Self::Village | Self::Water)
    }

    pub fn has_livestock(self) -> bool {
        matches!(self, Self::Pasture | Self::Coop | Self::Hives)
    }
}

/// People on a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Folk {
    pub cell: GridCell,
    pub count: u32,
    pub torch: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// From 0 to 23.
    pub hour: u32,
    /// From 1 to 12.
    pub month: u32,
    /// The moon of the wolves.
    pub wolf_moon: bool,
    /// In seconds since 1970.
    pub now: f64,
}

impl Moment {
    pub fn is_night(&self) -> bool {
        self.hour >= 20 || self.hour < 6
    }

    /// Hours until people go out again, to the nearest one.
    pub fn hours_to_morning(&self) -> f64 {
        f64::from((29 - self.hour) % 24 + 1)
    }

    fn is_winter(&self) -> bool {
        WILDLIFE.winter.den_months.contains(&self.month)
    }
}

/// What draws each diet, before the hunger.
fn appeal(diet: Diet, ground: Ground) -> f64 {
    use Ground::*;
    match (diet, ground) {
        (Diet::Leaves, Forest) => 1.0,
        (Diet::Leaves, GreenField) => 1.5,
        (Diet::Leaves, Orchard | YoungOrchard) => 1.2,
        (Diet::Leaves, Meadow) => 0.5,
        (Diet::Grass, Meadow) => 1.0,
        (Diet::Grass, Pasture) => 0.8,
        (Diet::Grass, GreenField) => 1.2,
        (Diet::Grass, Forest) => 0.2,
        (Diet::Omnivore, Forest) => 0.8,
        (Diet::Omnivore, RipeField) => 2.4,
        (Diet::Omnivore, Orchard | YoungOrchard) => 1.6,
        (Diet::Omnivore, Hives) => 2.6,
        (Diet::Omnivore, Meadow) => 0.4,
        (Diet::Meat, Forest) => 0.6,
        (Diet::Meat, Meadow) => 0.5,
        _ => 0.1,
    }
}

fn is_up(active: Active, hour: u32) -> bool {
    match active {
        Active::Night => hour >= 20 || hour < 6,
        Active::Dusk => (5..10).contains(&hour) || (17..22).contains(&hour),
        Active::Day => (7..19).contains(&hour),
    }
}

/// Whether the hunger sends it near people. Wolves only come at night.
pub fn is_bold(species: &Species, herd: &Herd, moment: &Moment) -> bool {
    let wolf_moon = moment.wolf_moon && species.slug == WOLF;
    let from = if wolf_moon { WILDLIFE.wolf_moon_bold_from } else { WILDLIFE.bold_from };
    hunger(herd, moment) >= from && (species.params.temper != Temper::Pack || moment.is_night())
}

fn hunger(herd: &Herd, moment: &Moment) -> f64 {
    herd.hunger * if moment.is_winter() { WILDLIFE.winter.hungry_factor } else { 1.0 }
}

/// Whether one species hunts the other.
pub fn hunts(hunter: &Species, prey: &Species) -> bool {
    WILDLIFE.attack.get(&hunter.slug).is_some_and(|attack| attack.contains_key(&prey.slug))
}

/// The chance that a hunt between wild animals takes one.
pub fn hunt_chance(hunter: &Species, prey: &Species, moment: &Moment) -> f64 {
    let season = match moment.month {
        month if SUMMER.contains(&month) => WILDLIFE.wild_hunt_season.summer,
        _ if moment.is_winter() => WILDLIFE.wild_hunt_season.winter,
        _ => 1.0,
    };
    WILDLIFE.attack[&hunter.slug][&prey.slug] * season
}

/// The next cell of a herd, next to its own or the same: the best of the seven, without looking
/// for a way. `others` are the herds around; `draw` gives numbers from 0 to 1.
pub fn decide(
    species: &Species,
    herd: &Herd,
    ground: impl Fn(GridCell) -> Ground,
    folk: &[Folk],
    others: &[(&Species, GridCell)],
    moment: &Moment,
    mut draw: impl FnMut() -> f64,
) -> (GridCell, Mood) {
    let life = &species.params;
    let here = herd.cell;
    if moment.is_winter() && WILDLIFE.winter.den_species.contains(&species.slug) {
        return (here, Mood::Den);
    }
    let hunger = hunger(herd, moment);
    let bold = is_bold(species, herd, moment);

    // Flight comes before anything else.
    let fearless = life.temper == Temper::Bold || (bold && matches!(life.temper, Temper::Pack | Temper::Sly));
    let alone = |folk: &Folk| folk.count < WILDLIFE.people.safe_group && !folk.torch;
    let people = folk
        .iter()
        .filter(|folk| hex_distance(here, folk.cell) <= life.senses && !(fearless && alone(folk)))
        .map(|folk| folk.cell);
    let fears_wolves = !matches!(species.slug.as_str(), WOLF | "bear" | "elephant");
    let wolves = others
        .iter()
        .filter(|(other, cell)| {
            fears_wolves && other.slug == WOLF && hex_distance(here, *cell) <= (life.senses - 2).max(2)
        })
        .map(|(_, cell)| *cell);
    let threats: Vec<GridCell> = people.chain(wolves).collect();
    if !threats.is_empty() {
        let away = |cell: &GridCell| {
            let far: i32 = threats.iter().map(|threat| hex_distance(*cell, *threat)).sum();
            (far, ground(*cell) == Ground::Forest)
        };
        // Reversed: the first of the best ones, as in the reference.
        let ways = here.neighbors().into_iter().rev().filter(|cell| ground(*cell).is_open());
        return (ways.max_by_key(away).unwrap_or(here), Mood::Flee);
    }

    if !is_up(life.active, moment.hour)
        && hunger < 0.8
        && (hex_distance(here, herd.den) <= 1 || draw() < 0.75)
    {
        return (here, Mood::Rest);
    }

    // At night, a starving hunter goes for what is easier than game.
    let prey = (life.diet == Diet::Meat && hunger > WILDLIFE.hunt_from && !(bold && moment.is_night()))
        .then(|| {
            others
                .iter()
                .filter(|(other, cell)| hunts(species, other) && hex_distance(here, *cell) <= 6)
                .map(|(_, cell)| *cell)
                .min_by_key(|cell| (hex_distance(here, *cell), cell.q, cell.r))
        })
        .flatten();

    let mut best = (f64::MIN, here);
    for cell in std::iter::once(here).chain(here.neighbors()) {
        let ground = ground(cell);
        if !ground.is_open() {
            continue;
        }
        let mut score = appeal(life.diet, ground) * (0.35 + hunger);
        // By day, it stays under cover.
        if matches!(life.temper, Temper::Pack | Temper::Shy | Temper::Sly)
            && ground != Ground::Forest
            && !moment.is_night()
        {
            score -= 0.5;
        }
        if ground.has_livestock() {
            let chased = |place: &Avoided| (place.q, place.r) == (cell.q, cell.r) && place.until > moment.now;
            score += if herd.avoids.iter().any(chased) {
                -3.0
            } else if life.diet != Diet::Grass && bold {
                2.2
            } else {
                -3.0
            };
        }
        if matches!(ground, Ground::RipeField | Ground::GreenField | Ground::Orchard | Ground::YoungOrchard) && !moment.is_night() {
            score -= 2.0;
        }
        score -= 0.35 * herd.trace.iter().filter(|past| **past == cell).count() as f64;
        score -= 0.05 * f64::from(hex_distance(cell, herd.den)) * if hunger < 0.4 { 1.6 } else { 0.5 };
        if let Some(prey) = prey {
            score += 1.4 * f64::from(hex_distance(here, prey) - hex_distance(cell, prey));
        }
        score += draw() * 0.35;
        if score > best.0 {
            best = (score, cell);
        }
    }
    let mood = match best.1 {
        _ if prey.is_some() => Mood::Stalk,
        cell if cell == here => Mood::Graze,
        _ => Mood::Roam,
    };
    (best.1, mood)
}
