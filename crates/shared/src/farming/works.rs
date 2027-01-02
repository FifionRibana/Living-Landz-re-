//! The four works of a field: which one it asks for, how long it takes, what it changes.

use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::{
    Climate, CropParams, FARMING, Field, FieldState, Plant, after_harvest, fertility_effect,
    growth_per_day, harvest, knowledge_effect, picking, remoteness, spread_manure, stage,
};
use crate::goods::temperature;

/// The most pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Encode, Decode, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Task {
    Harvest,
    Sow,
    Care,
    Plough,
}

/// What makes a harvest better or worse than the ordinary one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvestCause {
    Soil,
    Knowledge,
    Care,
    Waiting,
    Beasts,
}

impl Field {
    /// The work that can be done now, whether or not it is worth it.
    fn open_task(&self, plant: Plant, climate: &Climate) -> Option<Task> {
        match (self.state, plant) {
            // Trees are planted where nothing was ploughed.
            (FieldState::Marked, Plant::Orchard(_)) => Some(Task::Sow),
            (FieldState::Marked | FieldState::Cut | FieldState::Frozen, _) => Some(Task::Plough),
            (FieldState::Ploughed, _) => Some(Task::Sow),
            (FieldState::Sown, Plant::Orchard(orchard)) => {
                let fruits = picking(&orchard.params, month(climate.today), self.age_days, 0.0, climate.bloom_froze()) > 0.0;
                (fruits && self.waiting_days >= FARMING.picking_days).then_some(Task::Harvest)
            }
            (FieldState::Sown, Plant::Crop(_)) if self.growth >= 1.0 => Some(Task::Harvest),
            (FieldState::Sown, Plant::Crop(_)) => {
                (self.care + 1e-9 < self.care_asked()).then_some(Task::Care)
            }
        }
    }

    /// What this field asks for now, once brought up to date. `plant` is its own, nothing at rest.
    pub fn task(&self, plant: Option<Plant>, climate: &Climate) -> Option<Task> {
        let plant = plant?;
        let task = self.open_task(plant, climate)?;
        (task != Task::Sow || is_time_to_sow(plant, climate)).then_some(task)
    }

    /// The part of the care that this growth asks for so far.
    fn care_asked(&self) -> f64 {
        let reached = |from: &&super::Stage| **from <= stage(self.growth);
        FARMING.care_from.iter().filter(reached).count() as f64 / FARMING.care_from.len() as f64
    }

    /// Whether manure would not be wasted there.
    pub fn takes_manure(&self) -> bool {
        self.fertility + FARMING.manure <= 100.0
    }

    /// A work other than the harvest is done. False when there is nothing of the kind to do any
    /// more, and then nothing changes.
    pub fn work(&mut self, task: Task, plant: Plant, climate: &Climate, manured: bool) -> bool {
        if task == Task::Harvest || self.open_task(plant, climate) != Some(task) {
            return false;
        }
        match task {
            Task::Plough => {
                self.state = FieldState::Ploughed;
                if manured {
                    self.fertility = spread_manure(self.fertility, 1.0);
                }
            }
            Task::Sow => {
                self.state = FieldState::Sown;
                (self.growth, self.care, self.waiting_days, self.age_days, self.eaten) = (0.0, 0.0, 0.0, 0.0, 0.0);
            }
            Task::Care => self.care = (self.care + 1.0 / FARMING.care_from.len() as f64).min(1.0),
            Task::Harvest => {}
        }
        true
    }

    /// The harvest is brought in: its kilos, and the field goes on with its rotation. Nothing when
    /// there is nothing to harvest.
    pub fn reap(&mut self, plant: Plant, climate: &Climate, level: f64) -> Option<f64> {
        if self.open_task(plant, climate) != Some(Task::Harvest) {
            return None;
        }
        match plant {
            Plant::Crop(crop) => {
                let kilos = self.left(harvest(&crop.params, self.fertility, level, self.care, self.waiting_days));
                self.fertility = after_harvest(self.fertility, &crop.params);
                self.turn();
                Some(kilos)
            }
            Plant::Orchard(orchard) => {
                let kilos = picking(&orchard.params, month(climate.today), self.age_days, level, climate.bloom_froze());
                let kilos = self.left(kilos);
                (self.waiting_days, self.eaten) = (0.0, 0.0);
                Some(kilos)
            }
        }
    }

    /// Whether the rest is over, for the next crop to come.
    pub fn is_rested(&self) -> bool {
        self.crop.is_none() && self.growth >= 1.0 - 1e-9 && !self.rotation.is_empty()
    }

    /// On to the next of the rotation, which comes round again for ever. Without one, the same
    /// crop again.
    pub fn turn(&mut self) {
        if !self.rotation.is_empty() {
            self.rotation.push(self.crop.unwrap_or(0));
            self.crop = Some(self.rotation.remove(0)).filter(|&id| id != 0);
        }
        self.start_again();
        self.state = FieldState::Cut;
    }
}

/// From 1 to 12.
pub fn month(day_of_year: f64) -> u32 {
    const STARTS: [f64; 12] = [0., 31., 59., 90., 120., 151., 181., 212., 243., 273., 304., 334.];
    STARTS.iter().filter(|&&start| day_of_year >= start).count() as u32
}

/// It would grow today, and be ripe before a frost kills it.
fn is_time_to_sow(plant: Plant, climate: &Climate) -> bool {
    let Plant::Crop(crop) = plant else { return true };
    let mut grown = 0.0;
    for day in 0..366 {
        let today = temperature(climate.mean, (climate.today + f64::from(day)).floor());
        match growth_per_day(&crop.params, today, climate.water) {
            Some(per_day) if day > 0 || per_day > 0.0 => grown += per_day * climate.speed,
            _ => return false,
        }
        if grown >= 1.0 {
            return true;
        }
    }
    false
}

/// The hours of a task on a cell, for someone who goes at a speed of 1.
pub fn task_hours(task: Task, plant: Plant, distance: u32) -> f64 {
    let work = match plant {
        Plant::Orchard(_) => FARMING.orchard_h,
        Plant::Crop(crop) => {
            let rounds = if task == Task::Care { FARMING.care_from.len() as f64 } else { 1.0 };
            crop.params.work_h * FARMING.task_shares[&task] / rounds
        }
    };
    work * remoteness(distance)
}

/// What multiplies an ordinary harvest, the greatest effect first.
pub fn harvest_causes(fertility: f64, level: f64, care: f64, waited: f64, eaten: f64) -> [(HarvestCause, f64); 5] {
    let kept = 1.0 - ((waited - FARMING.spoil_after_days) * FARMING.spoil_per_day).clamp(0.0, 1.0);
    let mut causes = [
        (HarvestCause::Soil, fertility_effect(fertility)),
        (HarvestCause::Knowledge, knowledge_effect(level)),
        (HarvestCause::Care, 0.5 + 0.5 * care),
        (HarvestCause::Waiting, kept),
        (HarvestCause::Beasts, 1.0 - eaten),
    ];
    causes.sort_by(|a, b| (b.1 - 1.0).abs().total_cmp(&(a.1 - 1.0).abs()));
    causes
}

impl Field {
    /// The kilos to come from this crop, if the care still to give is given.
    pub fn expected(&self, crop: &CropParams, level: f64) -> f64 {
        self.left(harvest(crop, self.fertility, level, self.care_at_harvest(), self.waiting_days))
    }

    /// What the wild animals leave of a harvest.
    pub fn left(&self, kilos: f64) -> f64 {
        if self.eaten > 0.0 { (kilos * (1.0 - self.eaten)).round() } else { kilos }
    }

    /// The care the harvest will count: what is done, once it is too late to do more.
    pub fn care_at_harvest(&self) -> f64 {
        if self.state == FieldState::Sown && self.growth >= 1.0 { self.care } else { 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::catalogue;
    use super::*;
    use crate::TerrainChunkId;
    use crate::grid::GridCell;

    fn field(crop: i16, rotation: &[i16]) -> Field {
        Field {
            cell: GridCell { q: 0, r: 0 },
            chunk: TerrainChunkId { x: 0, y: 0 },
            crop: Some(crop),
            farm: Some(1),
            row_angle: 0,
            state: FieldState::Marked,
            growth: 0.0,
            care: 0.0,
            fertility: 70.0,
            waiting_days: 0.0,
            age_days: 0.0,
            eaten: 0.0,
            fenced: false,
            rotation: rotation.to_vec(),
            computed_at: 0.0,
        }
    }

    fn on(today: f64) -> Climate {
        Climate { mean: 10.0, water: super::super::ORDINARY_WATER, today, speed: 1.0 }
    }

    /// A farm that does at once all that its field asks for.
    fn live(field: &mut Field, from: f64, days: u32) -> Vec<(u32, Task, f64)> {
        let farming = catalogue();
        let mut done = vec![];
        for day in 0..days {
            let climate = on(from + f64::from(day));
            let of = |field: &Field| field.crop.and_then(|id| farming.plant(id));
            if day > 0 {
                field.pass(of(field), &climate, 1.0);
            }
            if field.is_rested() {
                field.turn();
            }
            while let Some(plant) = of(field)
                && let Some(task) = field.task(Some(plant), &climate)
            {
                let kilos = field.reap(plant, &climate, 9.0);
                assert!(kilos.is_some() || field.work(task, plant, &climate, false));
                done.push((day, task, kilos.unwrap_or_default()));
            }
        }
        done
    }

    #[test]
    fn a_field_goes_through_its_four_works_and_its_rotation() {
        use Task::*;
        // Wheat, then clover or any other crop, then a rest.
        let mut one = field(1, &[2, 0]);
        let done = live(&mut one, 170.0, 30);
        let tasks: Vec<_> = done.iter().map(|one| one.1).collect();
        let cycle = [Plough, Sow, Care, Care, Care, Harvest];
        assert_eq!(tasks[..6], cycle, "{done:?}");
        assert_eq!(tasks[6..12], cycle);
        // Seven days of rest, then the wheat again.
        assert_eq!(tasks[12..14], cycle[..2]);
        assert_eq!(done[12].0 - done[11].0, 7);
        assert_eq!((one.crop, &one.rotation[..]), (Some(1), &[2, 0][..]));
        // 180 on a soil of 70, at level 9, with all its care. The soil got better as it grew.
        assert_eq!(done[5].2, 188.0);
    }

    #[test]
    fn nothing_is_sown_that_would_not_ripen() {
        let farming = catalogue();
        let sown = |id, day| {
            let ready = Field { state: FieldState::Ploughed, ..field(id, &[]) };
            ready.task(farming.plant(id), &Climate { mean: 8.0, ..on(day) }) == Some(Task::Sow)
        };
        // Not in winter. At the end of September, wheat may pass the winter; buckwheat (5) would
        // freeze before it is ripe.
        assert!(!sown(1, 10.0) && sown(1, 120.0) && sown(1, 270.0));
        assert!(sown(5, 180.0) && !sown(5, 270.0));
    }

    #[test]
    fn a_missed_care_is_caught_up_until_the_harvest() {
        let farming = catalogue();
        let wheat = farming.plant(1).unwrap();
        let climate = on(180.0);
        let mut late = Field { state: FieldState::Sown, growth: 0.7, ..field(1, &[]) };
        for _ in 0..3 {
            assert_eq!(late.task(Some(wheat), &climate), Some(Task::Care));
            assert!(late.work(Task::Care, wheat, &climate, false));
        }
        assert!(late.care == 1.0 && late.task(Some(wheat), &climate).is_none());
        assert!(!late.work(Task::Care, wheat, &climate, false));
        let mut ripe = Field { growth: 1.0, care: 0.0, ..late };
        assert_eq!(ripe.task(Some(wheat), &climate), Some(Task::Harvest));
        // Without any care, half of it. The same crop comes again.
        assert_eq!(ripe.reap(wheat, &climate, 9.0), Some(90.0));
        assert_eq!((ripe.crop, ripe.state, ripe.fertility), (Some(1), FieldState::Cut, 62.0));
        assert!(ripe.reap(wheat, &climate, 9.0).is_none());
    }

    #[test]
    fn an_orchard_is_picked_each_week_of_its_months() {
        let farming = catalogue();
        let apple = farming.orchards.iter().find(|one| one.slug == "apple").unwrap();
        let plant = Plant::Orchard(apple);
        let mut trees = field(apple.id, &[]);
        assert_eq!(trees.task(Some(plant), &on(10.0)), Some(Task::Sow));
        assert!(trees.work(Task::Sow, plant, &on(10.0), false));
        (trees.age_days, trees.waiting_days) = (90.0, 90.0);
        assert_eq!(trees.task(Some(plant), &on(200.0)), None);
        let september = on(250.0);
        assert!(trees.reap(plant, &september, 9.0).unwrap() > 0.0);
        assert_eq!(trees.task(Some(plant), &september), None);
        trees.pass(Some(plant), &on(257.5), 7.5);
        assert_eq!(trees.task(Some(plant), &on(257.5)), Some(Task::Harvest));
        // A late frost took the flowers: no fruit in September.
        let cold = Climate { mean: 2.0, ..on(257.5) };
        assert!(cold.bloom_froze() && !on(257.5).bloom_froze());
        assert!(trees.task(Some(plant), &cold).is_none() && trees.reap(plant, &cold, 9.0).is_none());
        // Never in an ordinary year, where it is warm enough to plant one.
        let coldest = farming.orchards.iter().map(|one| one.params.temp_min).fold(f64::MAX, f64::min);
        assert!(!Climate { mean: coldest, ..cold }.bloom_froze());
        // Two months before the first fruits.
        assert!(Field { age_days: 59.0, ..trees.clone() }.task(Some(plant), &on(257.5)).is_none());
        assert_eq!([month(0.0), month(30.9), month(31.0), month(250.0), month(365.0)], [1, 1, 2, 9, 12]);
    }

    #[test]
    fn the_tasks_of_a_cycle_take_its_hours() {
        let farming = catalogue();
        let wheat = farming.plant(1).unwrap();
        let hours = |task| task_hours(task, wheat, 1);
        let cycle = hours(Task::Plough) + hours(Task::Sow) + 3.0 * hours(Task::Care) + hours(Task::Harvest);
        assert!((cycle - 10.0).abs() < 1e-9, "{cycle}");
        let [first, ..] = harvest_causes(30.0, 9.0, 0.9, 0.0, 0.0);
        assert_eq!(first.0, HarvestCause::Soil);
    }

    #[test]
    fn what_wild_animals_eat_is_missing_from_one_harvest() {
        let farming = catalogue();
        let plant = farming.plant(1).unwrap();
        let ripe = Field { state: FieldState::Sown, growth: 1.0, care: 1.0, fenced: true, ..field(1, &[]) };
        let whole = ripe.clone().reap(plant, &on(200.0), 9.0).unwrap();
        let mut eaten = Field { eaten: 0.25, ..ripe };
        assert_eq!(eaten.reap(plant, &on(200.0), 9.0), Some((whole * 0.75).round()));
        // The next one is whole again, and the fence still stands.
        assert_eq!((eaten.eaten, eaten.fenced), (0.0, true));
        eaten.leave();
        assert!(!eaten.fenced);
    }
}
