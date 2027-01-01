//! Where each animal of a herd is. The server only tells the cells: the places around them come
//! from the herd and the rank of the animal, the same from one image to the next.

use std::f32::consts::TAU;

use bevy::prelude::*;
use shared::ground::{chance, to_ground, to_world};
use shared::wildlife::{HerdView, Look, Mood, WILDLIFE};

use super::atlas::Pose;

/// Seconds to come in sight or to leave it.
const FADE: f64 = 1.5;
/// Seconds to spread again when their number changes.
const SPREAD: f64 = 6.0;
/// Of its length, between two times of its step.
const STRIDE: f32 = 0.25;

/// A herd in sight, or just out of it.
pub struct Walk {
    pub view: HerdView,
    look: &'static Look,
    /// On the ground, in radians.
    heading: f32,
    /// Where each animal leaves from and where it goes, in world units; the middle of the herd
    /// comes last.
    from: Vec<Vec2>,
    to: Vec<Vec2>,
    start: f64,
    end: f64,
    seen_from: f64,
    seen_until: f64,
}

/// An animal, ready to be drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beast {
    pub foot: Vec2,
    pub pose: Pose,
    pub mirrored: bool,
}

impl Walk {
    /// A herd that comes in sight. `center` gives the middle of its two cells, `free` tells where
    /// animals may stand.
    pub fn new(view: HerdView, look: &'static Look, center: [Vec2; 2], free: impl Fn(Vec2) -> bool, now: f64) -> Self {
        let [from, to] = center;
        let heading = heading(from, to).unwrap_or_else(|| chance(&[view.id as i64, -1]) * TAU);
        let places = places(&view, look, heading);
        Self {
            from: around(&places, from, &free),
            to: around(&places, to, &free),
            start: view.left_at,
            end: view.arrives_at,
            heading,
            look,
            seen_from: now,
            seen_until: f64::INFINITY,
            view,
        }
    }

    /// The server tells something new of it. Nobody jumps: each one leaves from where it is.
    pub fn follow(&mut self, view: HerdView, center: [Vec2; 2], free: impl Fn(Vec2) -> bool, now: f64) {
        self.seen_until = f64::INFINITY;
        if view.cell != self.view.cell || view.count != self.view.count {
            let [from, to] = center;
            let walks = view.cell != self.view.cell;
            if walks {
                // It may have crossed several cells since.
                let here = self.middle(now);
                self.heading = heading(if here.distance(to) > 1.0 { here } else { from }, to).unwrap_or(self.heading);
            }
            let goals = around(&places(&view, self.look, self.heading), to, free);
            let here = self.middle(now);
            let last = self.to.len() - 1;
            self.from = (0..goals.len())
                .map(|i| match i {
                    _ if i == goals.len() - 1 => here,
                    _ if i < last => self.place(i, now),
                    // Born, or come from the others.
                    _ => here + goals[i] - to,
                })
                .collect();
            self.to = goals;
            self.start = now;
            self.end = if walks { view.arrives_at } else { self.end.max(now + SPREAD) };
        }
        self.view = view;
    }

    pub fn lose(&mut self, now: f64) {
        self.seen_until = self.seen_until.min(now);
    }

    pub fn is_lost(&self, now: f64) -> bool {
        now > self.seen_until + FADE
    }

    /// From 0 to 1.
    pub fn shown(&self, now: f64) -> f32 {
        let since = (now - self.seen_from).min(self.seen_until + FADE - now) / FADE;
        since.clamp(0.0, 1.0) as f32
    }

    pub fn slug(&self) -> &'static str {
        &self.look.slug
    }

    /// In metres, as it is drawn.
    pub fn length(&self) -> f32 {
        self.look.draw.len * WILDLIFE.draw_scale
    }

    fn done(&self, now: f64) -> f32 {
        if now >= self.end { 1.0 } else { ((now - self.start) / (self.end - self.start)).max(0.0) as f32 }
    }

    fn place(&self, i: usize, now: f64) -> Vec2 {
        self.from[i].lerp(self.to[i], self.done(now))
    }

    /// Where the herd is, for its badge.
    pub fn middle(&self, now: f64) -> Vec2 {
        self.place(self.to.len() - 1, now)
    }

    pub fn beasts(&self, now: f64) -> impl Iterator<Item = Beast> {
        let done = self.done(now);
        (0..self.to.len() - 1).map(move |i| {
            let (from, to) = (self.from[i], self.to[i]);
            let draw = |key| chance(&[self.view.id as i64, i as i64, key]);
            let way = to - from;
            let (pose, mirrored) = if done < 1.0 && way.length() > 0.5 {
                let steps = to_ground(way).length() * done / (self.length() * STRIDE) + draw(1) * 2.0;
                (if steps as i64 % 2 == 0 { Pose::Walk1 } else { Pose::Walk2 }, way.x < 0.0)
            } else if self.view.mood == Mood::Graze {
                (if draw(2) < 0.6 { Pose::Graze } else { Pose::Stand }, draw(3) < 0.5)
            } else {
                (Pose::Stand, draw(3) < 0.5)
            };
            Beast { foot: from.lerp(to, done), pose, mirrored }
        })
    }
}

fn heading(from: Vec2, to: Vec2) -> Option<f32> {
    (from != to).then(|| to_ground(to - from).to_angle())
}

/// In world units, around the middle of the herd.
fn places(view: &HerdView, look: &Look, heading: f32) -> Vec<Vec2> {
    let mut drawn = 0;
    let draw = || {
        drawn += 1;
        chance(&[view.id as i64, drawn])
    };
    look.place(view.count, heading, draw).into_iter().map(to_world).collect()
}

/// Those who would stand in the water or in a house keep closer to the middle, which comes last.
fn around(places: &[Vec2], middle: Vec2, free: impl Fn(Vec2) -> bool) -> Vec<Vec2> {
    let stand = |place: &Vec2| {
        [1.0, 0.6, 0.3].iter().map(|part| middle + place * part).find(|p| free(*p)).unwrap_or(middle + place * 0.1)
    };
    places.iter().map(stand).chain([middle]).collect()
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;
    use shared::grid::GridCell;
    use shared::wildlife::look;

    const CENTERS: [Vec2; 3] = [Vec2::new(0.0, 0.0), Vec2::new(54.0, 0.0), Vec2::new(54.0, 31.0)];

    fn view(count: u16, from: usize, to: usize, left_at: f64) -> HerdView {
        let cell = |i: usize| GridCell { q: i as i32, r: 0 };
        let arrives_at = if from == to { 0.0 } else { left_at + 600.0 };
        HerdView { id: 7, species: 1, count, from: cell(from), cell: cell(to), mood: Mood::Roam, left_at, arrives_at }
    }

    fn feet(walk: &Walk, now: f64) -> Vec<Vec2> {
        walk.beasts(now).map(|beast| beast.foot).collect()
    }

    /// The farthest that one goes in between.
    fn leap(before: &[Vec2], after: &[Vec2]) -> f32 {
        before.iter().zip(after).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
    }

    #[test]
    fn they_walk_from_cell_to_cell_without_a_leap() {
        let free = |_| true;
        let wolves = look(1).unwrap();
        let mut walk = Walk::new(view(6, 0, 1, 1000.0), wolves, [CENTERS[0], CENTERS[1]], free, 1300.0);
        assert!(walk.middle(1300.0).distance(Vec2::new(27.0, 0.0)) < 0.01, "half of the way is done");
        assert!(walk.beasts(1300.0).all(|beast| !beast.mirrored && matches!(beast.pose, Pose::Walk1 | Pose::Walk2)));
        for second in 1300..1600 {
            let (before, after) = (feet(&walk, second as f64), feet(&walk, second as f64 + 1.0));
            assert!(leap(&before, &after) < 0.2);
        }
        // It turns. Told a little late, it still does not leap.
        let before = feet(&walk, 1601.5);
        walk.follow(view(6, 1, 2, 1600.0), [CENTERS[1], CENTERS[2]], free, 1601.5);
        assert_eq!(leap(&before, &feet(&walk, 1601.5)), 0.0);
        assert!(walk.middle(2200.0).distance(CENTERS[2]) < 1e-3);
        // One dies, then two join: the others do not leap.
        for (count, now) in [(5, 2300.0), (7, 2400.0)] {
            let before = feet(&walk, now);
            walk.follow(view(count, 2, 2, 0.0), [CENTERS[2]; 2], free, now);
            assert_eq!(feet(&walk, now).len(), usize::from(count));
            assert_eq!(leap(&before, &feet(&walk, now)), 0.0);
        }
        assert!(walk.beasts(2500.0).all(|beast| beast.pose == Pose::Stand));
    }

    #[test]
    fn no_more_than_sixty_are_drawn() {
        let walk = Walk::new(view(70, 0, 0, 0.0), look(9).unwrap(), [CENTERS[0]; 2], |_| true, 0.0);
        assert_eq!(walk.beasts(0.0).count(), 60);
    }

    #[test]
    fn they_keep_out_of_the_water() {
        let shore = |p: Vec2| p.x < 5.0;
        let walk = Walk::new(view(8, 0, 0, 0.0), look(4).unwrap(), [CENTERS[0]; 2], shore, 0.0);
        assert!(feet(&walk, 0.0).iter().all(|p| shore(*p)));
    }

    #[test]
    fn a_herd_out_of_sight_fades_then_is_forgotten() {
        let mut walk = Walk::new(view(3, 0, 0, 0.0), look(1).unwrap(), [CENTERS[0]; 2], |_| true, 100.0);
        assert_eq!((walk.shown(100.0), walk.shown(110.0)), (0.0, 1.0));
        walk.lose(200.0);
        walk.lose(201.0);
        assert!(walk.shown(200.75) < 0.6 && !walk.is_lost(201.0) && walk.is_lost(202.0));
        walk.follow(view(3, 0, 0, 0.0), [CENTERS[0]; 2], |_| true, 201.0);
        assert!(!walk.is_lost(300.0) && walk.shown(300.0) == 1.0);
    }

    #[test]
    fn a_heading_to_the_west_is_half_a_turn() {
        let east = heading(CENTERS[0], CENTERS[1]).unwrap();
        let west = heading(CENTERS[1], CENTERS[0]).unwrap();
        assert!(((east - west).abs() - PI).abs() < 1e-3);
    }
}
