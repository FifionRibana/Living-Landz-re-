//! The wild animals on a cell, in its sheet: the herds in sight, and the tracks a hunter reads.

use bevy::prelude::*;
use shared::grid::{GridCell, GridConfig};
use shared::wildlife::{HerdView, Mood, Track};

use super::clock;
use super::facts::{FRENCH, Facts, now};
use super::frame::spacer;
use super::sheet::slot;
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

#[derive(Clone, PartialEq)]
pub struct Sign {
    pub icon: &'static str,
    /// The species and how many.
    pub name: String,
    pub words: String,
}

pub fn read(facts: &Facts, grid: &GridConfig, cell: &GridCell) -> Vec<Sign> {
    let species = |id: i16| facts.game.name("species", id.into(), FRENCH).unwrap_or_else(|| Key::Unknown.into());
    let heading = |from: GridCell, to: GridCell| {
        let [from, to] = [from, to].map(|cell| grid.layout.hex_to_world_pos(cell.to_hex()));
        toward(to - from)
    };
    let seen = &facts.wildlife.0;
    // Between two cells, it is on both.
    let herds = seen.herds.iter().filter(|herd| herd.cell == *cell || (herd.from == *cell && herd.arrives_at > now() as f64));
    let herds = herds.map(|herd| Sign {
        icon: "renard",
        name: format!("{} × {}", species(herd.species), herd.count),
        words: does(herd, heading),
    });
    let tracks = seen.tracks.iter().filter_map(|track| {
        let (way, left) = passage(track, cell)?;
        let about = if track.about == 1 { Key::OneAnimal.into() } else { Key::AboutSoMany.with(track.about) };
        let ago = Key::SomeTimeAgo.with(clock::duration((now() as f64 - left).clamp(0.0, 1e6) as i32));
        let way = way.map(|(from, to)| heading(from, to).fr());
        Some(Sign {
            icon: "patte",
            name: Key::TracksOf.with(species(track.species)),
            words: [Some(about.as_str()), way, Some(ago.as_str())].into_iter().flatten().collect::<Vec<_>>().join(", "),
        })
    });
    herds.chain(tracks).collect()
}

fn does(herd: &HerdView, heading: impl Fn(GridCell, GridCell) -> Key) -> String {
    let mood: Key = match herd.mood {
        Mood::Den => Key::SleepsAllWinter,
        Mood::Rest => Key::Resting,
        Mood::Graze => Key::IsEating,
        Mood::Roam => Key::IsWalking,
        Mood::Stalk => Key::IsHunting,
        Mood::Flee => Key::IsFleeing,
    };
    if herd.from == herd.cell || herd.arrives_at <= now() as f64 {
        return mood.into();
    }
    format!("{}, {}", mood.fr(), heading(herd.from, herd.cell).fr())
}

/// The last time it left a cell, and its way there: toward the next cell or, at the end, from the
/// one before.
fn passage(track: &Track, cell: &GridCell) -> Option<(Option<(GridCell, GridCell)>, f64)> {
    let at = track.steps.iter().rposition(|(step, _)| step == cell)?;
    let step = |i: usize| track.steps.get(i).map(|(step, _)| *step);
    let ways = [(Some(*cell), step(at + 1)), (at.checked_sub(1).and_then(step), Some(*cell))];
    let near = |from: GridCell, to: GridCell| from.to_hex().unsigned_distance_to(to.to_hex()) == 1;
    let way = ways.into_iter().find_map(|(from, to)| Some((from?, to?)).filter(|(from, to)| near(*from, *to)));
    Some((way, track.steps[at].1))
}

/// A cell has one neighbour to the north, one to the south, and two on each side.
fn toward(way: Vec2) -> Key {
    match (way.x.abs() < 1.0, way.x > 0.0, way.y > 0.0) {
        (true, _, true) => Key::ToNorth,
        (true, _, false) => Key::ToSouth,
        (_, true, true) => Key::ToNorthEast,
        (_, true, false) => Key::ToSouthEast,
        (_, false, true) => Key::ToNorthWest,
        (_, false, false) => Key::ToSouthWest,
    }
}

impl Sign {
    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        slot(p, theme, None, |p| {
            p.spawn(theme.icon(self.icon, 22.0, theme::TEXT));
            p.spawn(Node { flex_grow: 1.0, ..column(-1.0) }).with_children(|p| {
                p.spawn(theme.bold(self.name.clone(), 15.0, theme::TEXT));
                p.spawn(theme.text(self.words.clone(), theme::MUTED));
            });
            spacer(p);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_shows_the_way_on_each_of_its_cells() {
        let at = |r| GridCell { q: 0, r };
        let track = Track { species: 1, about: 5, steps: vec![(at(0), 10.0), (at(1), 20.0), (at(0), 30.0), (at(5), 40.0)] };
        assert_eq!(passage(&track, &at(1)), Some((Some((at(1), at(0))), 20.0)));
        assert_eq!(passage(&track, &at(0)), Some((Some((at(1), at(0))), 30.0)), "the last time, from where it came");
        assert_eq!(passage(&track, &at(5)), Some((None, 40.0)), "the cells before were not read");
        assert_eq!(passage(&track, &at(2)), None);
    }

    #[test]
    fn north_is_up() {
        assert!(toward(Vec2::new(0.0, 40.0)) == Key::ToNorth && toward(Vec2::new(-50.0, -20.0)) == Key::ToSouthWest);
    }
}
