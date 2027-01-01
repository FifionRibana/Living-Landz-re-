//! The herds of the zones awake. All in memory, and nothing here reads the clock or the database.

use std::collections::{HashMap, HashSet};

use shared::grid::GridCell;
use shared::ground::chance;
use shared::protocol::messages::WildlifeMsg;
use shared::voronoi::hex_distance;
use shared::wildlife::{
    Eye, Folk, Ground, HUNT_PAUSE_H, Herd, Moment, Species, TRACE, WILDLIFE, Zone, decide, gather, hunt_chance, hunts, least,
};

/// No herd feels anything farther, nor wakes up nearer to people or to their land: farther than
/// the best eyes see one.
const FAR: i32 = 12;

/// No herd goes farther from its den, or the hungry ones would wander off for ever: a land as large
/// as a zone.
const RANGE: i32 = 13;

#[derive(Default)]
pub struct Wilds {
    /// The zones awake, and how many of each species live there, in the order of the species:
    /// those in herds, and the few left out.
    pub zones: HashMap<Zone, Vec<f64>>,
    pub herds: Vec<Herd>,
    pub folk: Vec<Folk>,
    /// What people built and sowed.
    pub works: HashMap<GridCell, Ground>,
    /// The land of the zones where herds walk.
    soil: HashMap<Zone, Vec<Ground>>,
    last_id: u64,
}

/// The zones within reach of some cells.
pub fn zones_near(cells: impl Iterator<Item = GridCell>) -> HashSet<Zone> {
    let corners = [(-FAR, -FAR), (-FAR, FAR), (FAR, -FAR), (FAR, FAR)];
    // A square on the map: the row goes down by half a cell for each column.
    cells
        .flat_map(|cell| {
            corners.map(|(column, row)| {
                let q = cell.q + column;
                Zone::of(GridCell { q, r: cell.r + cell.q.div_euclid(2) + row - q.div_euclid(2) })
            })
        })
        .collect()
}

impl Wilds {
    /// The herds as they were written.
    pub fn load(&mut self, herds: Vec<Herd>) {
        self.herds = herds;
        for herd in &mut self.herds {
            self.last_id += 1;
            herd.id = self.last_id;
        }
    }

    pub fn ground(&self, cell: GridCell) -> Ground {
        let zone = Zone::of(cell);
        let soil = || Some(self.soil.get(&zone)?[zone.index(cell)]);
        // A zone not looked at yet is a wall.
        self.works.get(&cell).copied().or_else(soil).unwrap_or(Ground::Water)
    }

    /// Puts the animals of a zone in herds. `first` when it wakes up: the same zone then always
    /// draws the same dens, and a part of an animal may be a whole one.
    pub fn settle(&mut self, species: &[Species], zone: Zone, moment: &Moment, speed: f64, first: bool) {
        let Some(total) = self.zones.get(&zone).cloned() else { return };
        for (one, total) in species.iter().zip(total) {
            let mut mine: Vec<&mut Herd> =
                self.herds.iter_mut().filter(|herd| herd.species == one.id && herd.home() == zone).collect();
            let mut left = total - mine.iter().map(|herd| f64::from(herd.count)).sum::<f64>();
            while left <= -1.0 {
                let Some(largest) = mine.iter_mut().max_by_key(|herd| herd.count) else { break };
                largest.count -= 1;
                left += 1.0;
            }
            let keys = [zone.x as i64, zone.y as i64, one.id as i64, if first { 0 } else { moment.now as i64 }];
            let mut drawn = 0;
            let mut draw = || {
                drawn += 1;
                f64::from(chance(&[keys[0], keys[1], keys[2], keys[3], drawn]))
            };
            let mut count = (left + if first { draw() } else { 0.0 }).max(0.0) as u16;
            for herd in &mut mine {
                let missing = one.params.group[0].saturating_sub(herd.count).min(count);
                herd.count += missing;
                count -= missing;
            }
            if f64::from(count) < least(one) {
                continue;
            }
            let (forest, open) = self.dens(zone, one);
            for mut herd in gather(one, count, &forest, &open, &mut draw) {
                self.last_id += 1;
                herd.id = self.last_id;
                // Spread over time: they must not all decide at once.
                herd.arrives_at = moment.now + draw() * travel(one, speed);
                self.herds.push(herd);
            }
        }
        self.herds.retain(|herd| herd.count > 0);
    }

    /// Where a species may live in a zone: in the forest and in the open, out of reach of people
    /// if it can.
    fn dens(&self, zone: Zone, species: &Species) -> (Vec<GridCell>, Vec<GridCell>) {
        let folk: Vec<GridCell> = self.folk.iter().map(|folk| folk.cell).filter(|cell| near(*cell, zone)).collect();
        let quiet = |cell: &GridCell| folk.iter().all(|one| hex_distance(*one, *cell) > species.params.senses);
        let of = |ground| -> Vec<GridCell> { zone.cells().filter(|cell| self.ground(*cell) == ground).collect() };
        let (forest, open) = (of(Ground::Forest), of(Ground::Meadow));
        let [far_forest, far_open] =
            [&forest, &open].map(|cells| cells.iter().copied().filter(quiet).collect::<Vec<_>>());
        if far_forest.is_empty() && far_open.is_empty() { (forest, open) } else { (far_forest, far_open) }
    }

    /// Only keeps some zones awake, and gives what the others have. A herd that walks in a zone
    /// still awake stays there, and now belongs to it.
    pub fn sleep(&mut self, species: &[Species], awake: &HashSet<Zone>) -> Vec<(Zone, Vec<f64>)> {
        for herd in &mut self.herds {
            let (home, here) = (herd.home(), Zone::of(herd.cell));
            if awake.contains(&home) || !awake.contains(&here) || !self.zones.contains_key(&here) {
                continue;
            }
            let Some(kind) = species.iter().position(|one| one.id == herd.species) else { continue };
            let count = f64::from(herd.count);
            if let Some(total) = self.zones.get_mut(&home) {
                total[kind] = (total[kind] - count).max(0.0);
                self.zones.get_mut(&here).unwrap()[kind] += count;
                herd.den = herd.cell;
            }
        }
        self.herds.retain(|herd| awake.contains(&herd.home()));
        self.zones.extract_if(|zone, _| !awake.contains(zone)).collect()
    }

    /// Learns the land of the zones awake and of those around, and forgets the rest.
    pub fn learn(&mut self, awake: &HashSet<Zone>, soil: impl Fn(Zone) -> Vec<Ground>) {
        let known: HashSet<Zone> = awake.iter().flat_map(|zone| zone.neighbors().chain([*zone])).collect();
        self.soil.retain(|zone, _| known.contains(zone));
        for zone in known {
            self.soil.entry(zone).or_insert_with(|| soil(zone));
        }
    }

    /// The herds that have arrived decide where to go next. Gives how many did.
    pub fn step(&mut self, species: &[Species], moment: &Moment, speed: f64) -> usize {
        let kind = |id: i16| species.iter().position(|one| one.id == id);
        let mut decided = 0;
        for i in 0..self.herds.len() {
            let herd = &self.herds[i];
            if herd.arrives_at > moment.now {
                continue;
            }
            let Some(one) = kind(herd.species).map(|kind| &species[kind]) else { continue };
            decided += 1;
            let mut drawn = 0;
            let mut draw = || {
                drawn += 1;
                f64::from(chance(&[herd.id as i64, moment.now as i64, drawn]))
            };
            let from_den = hex_distance(herd.cell, herd.den);
            let ground = |cell| {
                let far = hex_distance(cell, herd.den);
                if far > RANGE && far > from_den { Ground::Village } else { self.ground(cell) }
            };
            let others: Vec<(&Species, GridCell)> = self
                .herds
                .iter()
                .enumerate()
                .filter(|(j, other)| *j != i && hex_distance(other.cell, herd.cell) <= FAR)
                .filter_map(|(_, other)| Some((&species[kind(other.species)?], other.cell)))
                .collect();
            let (cell, mood) = decide(one, herd, |cell| ground(cell), &self.folk, &others, moment, &mut draw);

            // A hunt, once it has caught up with its prey. It only feeds the hunters: what they eat
            // is in the days of the zone, or the prey would be counted twice.
            let ready = herd.hunger > WILDLIFE.hunt_from && herd.hunts_at <= moment.now;
            let prey = self.herds.iter().position(|other| {
                ready
                    && hex_distance(other.cell, cell) <= 1
                    && kind(other.species).is_some_and(|kind| hunts(one, &species[kind]))
            });
            let caught = prey.is_some_and(|prey| {
                let prey = &species[kind(self.herds[prey].species).expect("just found")];
                draw() < hunt_chance(one, prey, moment)
            });

            let travel = travel(one, speed);
            let herd = &mut self.herds[i];
            herd.go(cell, mood);
            herd.wait(one, one.params.minutes_per_cell / 1440.0);
            herd.avoids.retain(|place| place.until > moment.now);
            herd.arrives_at = moment.now + travel;
            if prey.is_some() {
                herd.hunts_at = moment.now + HUNT_PAUSE_H * 3600.0 / speed;
            }
            if caught {
                herd.hunger = 0.0;
            }
        }
        decided
    }

    /// What these people see, and the tracks they read.
    pub fn seen_by(&self, eyes: &[Eye], species: &[Species], moment: &Moment, speed: f64) -> WildlifeMsg {
        let mut seen = WildlifeMsg::default();
        let Some(first) = eyes.first() else { return seen };
        let reach = eyes.iter().map(|eye| hex_distance(first.cell, eye.cell)).max().unwrap_or(0) + FAR + TRACE as i32;
        let night = moment.is_night();
        for herd in self.herds.iter().filter(|herd| hex_distance(first.cell, herd.cell) <= reach) {
            let Some(one) = species.iter().find(|one| one.id == herd.species) else { continue };
            let travel = travel(one, speed);
            if eyes.iter().any(|eye| eye.sees(herd.cell, herd.count, night)) {
                seen.herds.push(herd.view(travel));
            }
            seen.tracks.extend(herd.track(eyes, travel));
        }
        seen
    }
}

/// Seconds from a cell to the next one.
fn travel(species: &Species, speed: f64) -> f64 {
    species.params.minutes_per_cell * 60.0 / speed
}

/// Whether a cell is less than a zone away from another zone.
fn near(cell: GridCell, zone: Zone) -> bool {
    let at = Zone::of(cell);
    (at.x - zone.x).abs() <= 1 && (at.y - zone.y).abs() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::wildlife::{Land, Mood, capacity};
    use shared::BiomeTypeEnum;

    fn species() -> Vec<Species> {
        let file = include_str!("../../../../tools/game_seed/data/betes.json");
        let mut file: serde_json::Value = serde_json::from_str(file).unwrap();
        for row in file["wild"].as_array_mut().unwrap() {
            row["params"] = row.clone();
        }
        serde_json::from_value(file["wild"].take()).unwrap()
    }

    /// Woods and meadows, a lake here and there.
    fn soil(zone: Zone) -> Vec<Ground> {
        let of = |cell: GridCell| match chance(&[1, cell.q.div_euclid(4) as i64, cell.r.div_euclid(4) as i64]) {
            draw if draw < 0.05 => Ground::Water,
            draw if draw < 0.65 => Ground::Forest,
            _ => Ground::Meadow,
        };
        zone.cells().map(of).collect()
    }

    /// Ten minutes past midnight of some day, in `month`.
    fn at(minutes: f64, month: u32) -> Moment {
        Moment { hour: (minutes / 60.0) as u32 % 24, month, wolf_moon: false, now: 1.8e9 + minutes * 60.0 }
    }

    /// A square of zones of a temperate forest, all awake, with a village in each one in `towns`.
    fn country(species: &[Species], side: i32, towns: i32, minutes: f64) -> Wilds {
        let land = Land {
            biomes: HashMap::from([(BiomeTypeEnum::TemperateRainForest, 0.55), (BiomeTypeEnum::Grassland, 0.45)]),
            mean: 9.0,
            cover: 1.0,
        };
        let count: Vec<f64> = species.iter().map(|one| capacity(one, &land)).collect();
        let zones: Vec<Zone> = (0..side * side).map(|i| Zone { x: i % side, y: i / side }).collect();
        let mut wilds = Wilds::default();
        for zone in zones.iter().step_by(towns as usize) {
            let middle = zone.cells().nth(12 * 24 + 12).unwrap();
            wilds.works.extend(middle.neighbors().into_iter().chain([middle]).map(|cell| (cell, Ground::Village)));
            wilds.folk.extend(middle.neighbors().into_iter().map(|cell| Folk { cell, count: 2, torch: false }));
        }
        wilds.zones = zones.iter().map(|zone| (*zone, count.clone())).collect();
        wilds.learn(&zones.iter().copied().collect(), soil);
        for zone in &zones {
            wilds.settle(species, *zone, &at(minutes, 7), 1.0, true);
        }
        wilds
    }

    fn all(wilds: &Wilds, one: &Species) -> u32 {
        wilds.herds.iter().filter(|herd| herd.species == one.id).map(|herd| u32::from(herd.count)).sum()
    }

    fn total(wilds: &Wilds, kind: usize) -> f64 {
        wilds.zones.values().map(|count| count[kind]).sum()
    }

    #[test]
    fn herds_live_a_month_without_getting_lost() {
        let species = species();
        let mut wilds = country(&species, 3, 9, 0.0);
        // Every animal is counted, but the few that make no herd; and three zones out of four have
        // their bear.
        for (kind, one) in species.iter().enumerate() {
            let (herds, total) = (f64::from(all(&wilds, one)), total(&wilds, kind));
            assert!(herds <= total + 9.0 && herds >= total - 9.0 * least(one) - 9.0, "{} {herds} {total}", one.slug);
        }
        assert!(all(&wilds, &species[1]) >= 4, "bears");
        let out_of_reach = |herd: &Herd, wilds: &Wilds| {
            let senses = species.iter().find(|one| one.id == herd.species).unwrap().params.senses;
            wilds.folk.iter().all(|folk| hex_distance(folk.cell, herd.cell) > senses)
        };
        assert!(wilds.herds.iter().all(|herd| out_of_reach(herd, &wilds)));

        let before: Vec<u32> = species.iter().map(|one| all(&wilds, one)).collect();
        let (mut strays, mut busiest, mut decided, mut hunger) = (0, 0, 0, Vec::new());
        for minute in 0..30 * 24 * 60 {
            let now = wilds.step(&species, &at(f64::from(minute), 7), 1.0);
            decided += now;
            busiest = busiest.max(now);
            if minute % 60 == 0 {
                for herd in &wilds.herds {
                    assert!(!matches!(wilds.ground(herd.cell), Ground::Village | Ground::Water));
                    if herd.species == species[0].id {
                        hunger.push(herd.hunger);
                    }
                    strays += usize::from(Zone::of(herd.cell) != herd.home());
                }
            }
        }
        // They do cross the edges, and nobody disappears.
        assert!(strays > 0);
        assert_eq!(species.iter().map(|one| all(&wilds, one)).collect::<Vec<_>>(), before);
        // The wolves find game: they are seldom starving.
        let starving = hunger.iter().filter(|hunger| **hunger >= WILDLIFE.bold_from).count();
        assert!(starving * 5 < hunger.len(), "{starving} of {}", hunger.len());
        let mean = decided / (30 * 24 * 60);
        assert!(busiest < mean * 3, "{busiest} decisions in a minute, {mean} usually");
    }

    #[test]
    fn a_herd_changes_zone_and_a_birth_finds_its_herd() {
        let species = species();
        let mut wilds = country(&species, 2, 9, 0.0);
        let (left, right) = (Zone { x: 0, y: 0 }, Zone { x: 1, y: 0 });
        let deer = species.iter().position(|one| one.slug == "redDeer").unwrap();
        let stray = wilds.herds.iter().position(|herd| herd.species == species[deer].id && herd.home() == left).unwrap();
        wilds.herds[stray].cell = right.cells().next().unwrap();
        let (id, n) = (wilds.herds[stray].id, f64::from(wilds.herds[stray].count));
        let (before_left, before_right) = (wilds.zones[&left][deer], wilds.zones[&right][deer]);

        let asleep = wilds.sleep(&species, &HashSet::from([right]));
        assert_eq!(asleep.len(), 3);
        let left_count = &asleep.iter().find(|(zone, _)| *zone == left).unwrap().1;
        assert!((left_count[deer] - (before_left - n)).abs() < 1e-9);
        assert!((wilds.zones[&right][deer] - (before_right + n)).abs() < 1e-9);
        assert!(wilds.herds.iter().any(|herd| herd.id == id) && wilds.herds.iter().all(|herd| herd.home() == right));

        // Births go to the herds too small, deaths come from the largest.
        let sizes = |wilds: &Wilds| all(wilds, &species[deer]);
        wilds.herds.iter_mut().find(|herd| herd.id == id).unwrap().count = 1;
        wilds.zones.get_mut(&right).unwrap()[deer] = f64::from(sizes(&wilds)) + 2.5;
        let (herds, before) = (wilds.herds.len(), sizes(&wilds));
        wilds.settle(&species, right, &at(0.0, 7), 1.0, false);
        assert_eq!((wilds.herds.len(), sizes(&wilds)), (herds, before + 2));
        assert_eq!(wilds.herds.iter().find(|herd| herd.id == id).unwrap().count, 3);
        wilds.zones.get_mut(&right).unwrap()[deer] = 0.0;
        wilds.settle(&species, right, &at(0.0, 7), 1.0, false);
        assert_eq!(sizes(&wilds), 0);
    }

    #[test]
    fn bears_sleep_all_winter() {
        let species = species();
        let mut wilds = country(&species, 2, 9, 0.0);
        (0..24 * 60).step_by(5).for_each(|minute| {
            wilds.step(&species, &at(f64::from(minute), 1), 1.0);
        });
        let bears = wilds.herds.iter().filter(|herd| herd.species == species[1].id);
        assert!(bears.clone().count() > 0);
        assert!(bears.into_iter().all(|bear| bear.mood == Mood::Den && bear.cell == bear.den));
    }

    #[test]
    fn a_player_is_only_told_what_their_people_see() {
        let species = species();
        let mut wilds = country(&species, 2, 9, 0.0);
        for minute in 0..12 * 60 {
            wilds.step(&species, &at(f64::from(minute), 7), 1.0);
        }
        let center = wilds.folk[0].cell;
        let eye = |reads_tracks| Eye { cell: center, perception: 11, reads_tracks };
        let (noon, night) = (at(12.0 * 60.0, 7), at(23.0 * 60.0, 7));
        assert_eq!(wilds.seen_by(&[], &species, &noon, 1.0), WildlifeMsg::default());

        let far = |view: &shared::wildlife::HerdView| hex_distance(view.cell, center) - i32::from(view.count > 10);
        let by_day = wilds.seen_by(&[eye(false)], &species, &noon, 1.0);
        assert!(!by_day.herds.is_empty() && by_day.herds.iter().all(|view| far(view) <= 7));
        assert!(by_day.herds.len() < wilds.herds.len() && by_day.tracks.is_empty());
        let by_night = wilds.seen_by(&[eye(false)], &species, &night, 1.0);
        assert!(by_night.herds.iter().all(|view| far(view) <= 4));

        let hunter = wilds.seen_by(&[eye(true)], &species, &noon, 1.0);
        assert_eq!(hunter.herds, by_day.herds);
        assert!(!hunter.tracks.is_empty());
        for track in &hunter.tracks {
            assert!(track.steps.iter().all(|(cell, left)| hex_distance(*cell, center) <= 10 && *left <= noon.now));
        }
    }

    /// `cargo test --release -p server --lib measure -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn measure_one_zone_then_two_hundred() {
        let species = species();
        for side in [1, 14] {
            let started = std::time::Instant::now();
            let mut wilds = country(&species, side, 2, 17.0 * 60.0);
            let woken = started.elapsed();
            let (herds, mut slowest, mut decided) = (wilds.herds.len(), 0.0f64, 0);
            let started = std::time::Instant::now();
            // An evening of six hours, a second at a time.
            for second in 0..6 * 3600 {
                let one = std::time::Instant::now();
                decided += wilds.step(&species, &at(17.0 * 60.0 + f64::from(second) / 60.0, 10), 1.0);
                slowest = slowest.max(one.elapsed().as_secs_f64());
            }
            println!(
                "{} zone(s), {herds} herds: woken in {woken:?}, {:.2} decisions a second, {:.1} µs of work a second, {:.2} ms at worst",
                side * side,
                f64::from(decided as u32) / 21_600.0,
                started.elapsed().as_secs_f64() * 1e6 / 21_600.0,
                slowest * 1e3
            );
            let eyes: Vec<Eye> = wilds.folk.iter().take(40).map(|folk| Eye { cell: folk.cell, perception: 11, reads_tracks: true }).collect();
            let started = std::time::Instant::now();
            let seen = wilds.seen_by(&eyes, &species, &at(20.0 * 60.0, 10), 1.0);
            println!("  a player of {} people sees {} herds, {} tracks: {:?}", eyes.len(), seen.herds.len(), seen.tracks.len(), started.elapsed());
        }
    }
}
