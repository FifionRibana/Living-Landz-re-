use serde::{Deserialize, Serialize};

use super::settings::{ORDINARY_EYE, SIGHT, TRACKS};
use super::{Herd, Mood};
use crate::grid::GridCell;
use crate::voronoi::hex_distance;

/// Someone who looks around.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub cell: GridCell,
    pub perception: i32,
    /// A hunter or a scout.
    pub reads_tracks: bool,
}

impl Eye {
    /// Whether they see a herd of `count` animals on a cell.
    pub fn sees(&self, cell: GridCell, count: u16, night: bool) -> bool {
        let keen = (self.perception - ORDINARY_EYE).div_euclid(4);
        hex_distance(self.cell, cell) <= SIGHT[usize::from(night)] + keen + i32::from(count > 10)
    }

    pub fn reads(&self, cell: GridCell) -> bool {
        self.reads_tracks && hex_distance(self.cell, cell) <= TRACKS
    }
}

/// All that a player knows of a herd someone of theirs sees. Times in seconds since 1970.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HerdView {
    pub id: u64,
    pub species: i16,
    pub count: u16,
    /// Where it comes from, if it walks, and where it is or arrives.
    pub from: GridCell,
    pub cell: GridCell,
    pub mood: Mood,
    /// Both 0 when it stays on its cell.
    pub left_at: f64,
    pub arrives_at: f64,
}

/// What a hunter reads on the ground. It never tells where the herd is now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub species: i16,
    /// How many, roughly.
    pub about: u16,
    /// From one cell to the next, the oldest first, with when the herd left each one.
    pub steps: Vec<(GridCell, f64)>,
}

impl Herd {
    /// `travel`: seconds it takes from a cell to the next.
    pub fn view(&self, travel: f64) -> HerdView {
        let from = self.trace.last().copied().unwrap_or(self.cell);
        let walks = from != self.cell;
        HerdView {
            id: self.id,
            species: self.species,
            count: self.count,
            from,
            cell: self.cell,
            mood: self.mood,
            left_at: if walks { self.arrives_at - travel } else { 0.0 },
            arrives_at: if walks { self.arrives_at } else { 0.0 },
        }
    }

    /// The part of its tracks that these people read.
    pub fn track(&self, eyes: &[Eye], travel: f64) -> Option<Track> {
        let mut steps: Vec<(GridCell, f64)> = Vec::new();
        for (ago, cell) in self.trace.iter().rev().enumerate() {
            let left_at = self.arrives_at - travel * (ago + 1) as f64;
            // Where it still is, or stayed a while: only the last time counts.
            let stayed = steps.last().map_or(self.cell, |(next, _)| *next) == *cell;
            if !stayed && eyes.iter().any(|eye| eye.reads(*cell)) {
                steps.push((*cell, (left_at / 60.0).round() * 60.0));
            }
        }
        steps.reverse();
        (!steps.is_empty()).then(|| Track { species: self.species, about: roughly(self.count), steps })
    }
}

/// The nearest of a few round numbers.
fn roughly(count: u16) -> u16 {
    [1, 2, 3, 5, 8, 12, 20, 30, 50, 80].into_iter().min_by_key(|round: &u16| round.abs_diff(count)).unwrap_or(count)
}
