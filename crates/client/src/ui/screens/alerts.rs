//! What needs care: at most one alert for each subject, whatever the number of things.

use bevy::prelude::*;
use shared::goods::building_level;
use shared::grid::GridCell;
use shared::territory::TERRITORY;
use shared::wildlife::{Flock, FlockView, Guard, look};

use super::facts::{Facts, now};
use super::flock::guard_name;
use super::object::{Object, lost_soon, object};
use super::{Go, Nav};
use crate::ui::text::{self, Key};

/// An object is told about under this condition, as a roof that leaks.
const WORN_OUT: f32 = 25.0;
/// How long a visit of wild animals is told about, in seconds.
const NEWS: f64 = 86_400.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Worry {
    Closed,
    Leaking,
    /// Buildings that no street reaches.
    NoStreet,
    Objects,
    Food,
    /// Parcels that nobody guards.
    Unguarded,
    /// Wild animals came to the flock of this cell. What is counted is the night: a visit heard
    /// comes back only for another one.
    Raid(GridCell),
}

#[derive(Clone, PartialEq)]
pub struct Alert {
    pub worry: Worry,
    /// How many things it is about.
    pub count: usize,
    pub title: String,
    pub text: String,
    pub go: Go,
}

impl Alert {
    pub fn new(worry: Worry, count: usize, text: String, go: Go) -> Self {
        let (one, more) = match worry {
            Worry::Closed => (Key::BuildingClosed, Key::BuildingsClosed),
            Worry::Leaking => (Key::RoofLeaks, Key::RoofsLeak),
            Worry::NoStreet => (Key::BuildingAlone, Key::BuildingsAlone),
            Worry::Unguarded => (Key::LandAlone, Key::LandsAlone),
            Worry::Objects => (Key::ObjectWornOut, Key::ObjectsWornOut),
            Worry::Food => (Key::FoodLost, Key::FoodLost),
            Worry::Raid(_) => unreachable!("see `Alert::raid`"),
        };
        let title = if count == 1 { one.into() } else { more.with(text::count(count)) };
        Self { worry, count, title, text, go }
    }

    /// One for each place and night, whatever the number of attacks.
    pub fn raid(flock: &FlockView, slug: &str) -> Option<Self> {
        let raid = flock.raid?;
        let around = match flock.kind {
            Flock::Sheep => Key::AroundSheepfold,
            Flock::Hens => Key::AroundCoop,
            Flock::Hives => Key::AroundHives,
        };
        let title = match slug {
            "wolf" => Key::PackAround,
            "fox" => Key::FoxAround,
            _ => Key::BearAround,
        };
        let text = if raid.taken > 0 {
            Key::TakenThatNight.with(raid.taken).replacen("{}", &flock.count.to_string(), 1)
        } else {
            let stopped = if raid.guard == Guard::OpenFlock { Key::LeftAlone.into() } else {
                Key::StoppedBy.with(guard_name(raid.guard).fr().to_lowercase())
            };
            format!("{stopped} {}", Key::BackInDays.with(text::decimal(flock.kind.respite_days(raid.guard))))
        };
        Some(Self {
            worry: Worry::Raid(flock.cell),
            count: raid.night().max(1) as usize,
            title: title.with(around.fr()),
            text,
            go: Go::Cell(flock.cell),
        })
    }

    pub fn icon(&self) -> &'static str {
        match self.worry {
            Worry::Closed | Worry::Leaking => "maison",
            Worry::NoStreet => "route",
            Worry::Unguarded => "bouclier",
            Worry::Objects => "usure",
            Worry::Food => "stock",
            Worry::Raid(_) => "patte",
        }
    }
}

/// The player has read an alert about so many things.
#[derive(Component, Clone, Copy)]
pub struct Heard(pub Worry, pub usize);

/// How well people work where no street leads, in percent.
pub fn alone_percent() -> f64 {
    (TERRITORY.placement.isolated.work * 100.0).round()
}

/// The most pressing first.
pub fn alerts(facts: &Facts) -> Vec<Alert> {
    let recent = |flock: &&FlockView| flock.raid.is_some_and(|raid| now() as f64 - raid.at < NEWS);
    let raids = facts.flocks.0.iter().filter(recent);
    let raids = raids.filter_map(|flock| Alert::raid(flock, &look(flock.raid?.species)?.slug));
    let mut all: Vec<Alert> = raids.collect();
    // The server sends the most worn first.
    let worn = facts.stock.worn_buildings.iter().flatten();
    for (worry, slug, effect) in [
        (Worry::Closed, "closed", Key::NobodyThere),
        (Worry::Leaking, "leaking", Key::LivesWorse),
    ] {
        let mut those = worn.clone().filter(|one| building_level(one.condition.into()).slug == slug);
        let count = those.clone().count();
        if let Some(worst) = those.next() {
            let name = facts.game.building_type_name(worst.building_type_id.into(), super::facts::FRENCH);
            let text = format!("{} {}", worst_of(count, name, worst.condition), effect.fr());
            all.push(Alert::new(worry, count, text, Go::Cell(worst.cell)));
        }
    }
    if let Some((cell, kind)) = facts.domain.isolated.first() {
        let name = kind.map_or(Key::Unknown.into(), |kind| facts.building_name(kind));
        let count = facts.domain.isolated.len();
        let first = if count == 1 { format!("{name}.") } else { Key::NameAndOthers.with(name) };
        let text = format!("{first} {}", Key::WorksAlone.with(alone_percent()));
        all.push(Alert::new(Worry::NoStreet, count, text, Go::Cell(*cell)));
    }
    all.extend(super::lands::alert(facts));
    let lord = facts.player.lord.as_ref();
    let stock = lord.and_then(|lord| facts.stock.get_inventory(lord.id)).into_iter().flatten();
    let stock: Vec<Object> = stock.map(|pile| object(facts, &[], None, pile)).collect();
    let condition = |one: &&Object| one.condition.filter(|&points| points < WORN_OUT);
    let mut worn: Vec<_> = stock.iter().filter_map(|one| Some((condition(&one)?, one))).collect();
    worn.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((points, worst)) = worn.first() {
        let text = worst_of(worn.len(), worst.name.clone(), *points);
        let text = format!("{text} {}", Key::NeedsCraftsman.fr());
        all.push(Alert::new(Worry::Objects, worn.len(), text, Go::Pile(worst.id)));
    }
    if let Some(text) = lost_soon(&stock) {
        let soon = stock.iter().filter(|one| one.lost_soon());
        let first = soon.clone().min_by(|a, b| a.fresh.unwrap().1.total_cmp(&b.fresh.unwrap().1));
        let go = first.map_or(Go::Pile(0), |one| Go::Pile(one.id));
        let text = Key::WithinThreeDays.with(text);
        all.push(Alert::new(Worry::Food, soon.count(), text, go));
    }
    all
}

/// « Forge, état 12 sur 100. », or the worst of several.
fn worst_of(count: usize, name: String, condition: f32) -> String {
    let words = Key::NameAndState.with(name).replacen("{}", &(condition as i32).to_string(), 1);
    if count > 1 { Key::TheWorst.with(words) } else { words }
}

/// The first the player has not read yet. What rots is told in the lists only: it happens every
/// day.
pub fn unheard(nav: &Nav, alerts: Vec<Alert>) -> Option<Alert> {
    let new = |one: &Alert| one.count > nav.heard.get(&one.worry).copied().unwrap_or(0);
    alerts.into_iter().find(|one| one.worry != Worry::Food && new(one))
}

/// An alert heard comes back only when there is more to say about it.
pub(super) fn hear(
    pressed: Query<(&Interaction, &Heard), Changed<Interaction>>,
    facts: Facts,
    mut nav: ResMut<Nav>,
) {
    for (interaction, Heard(worry, count)) in &pressed {
        if *interaction == Interaction::Pressed {
            nav.heard.insert(*worry, *count);
        }
    }
    if nav.heard.is_empty() || !(facts.stock.is_changed() || facts.flocks.is_changed() || facts.standing.is_changed()) {
        return;
    }
    let now = alerts(&facts);
    nav.heard.retain(|worry, count| {
        let one = now.iter().find(|one| one.worry == *worry);
        *count = one.map_or(0, |one| one.count.min(*count));
        *count > 0
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_told_about_once_a_night() {
        let raid = |at, taken, guard| Some(shared::wildlife::Raid { species: 1, guard, taken, at });
        let cell = GridCell { q: 3, r: 4 };
        let mut flock = FlockView {
            cell,
            kind: Flock::Sheep,
            count: 37,
            fenced: false,
            shepherd: false,
            indoors: false,
            alone: false,
            raid: raid(1.8e9, 3, Guard::OpenFlock),
        };
        let first = Alert::raid(&flock, "wolf").unwrap();
        assert_eq!(first.title, "Une meute tourne autour de la bergerie");
        assert_eq!(first.text, "Perdus cette nuit : 3. Il en reste 37.");
        let mut nav = Nav::default();
        nav.heard.insert(first.worry, first.count);
        flock.raid = raid(1.8e9 + 3600.0, 5, Guard::OpenFlock);
        assert!(unheard(&nav, vec![Alert::raid(&flock, "wolf").unwrap()]).is_none(), "the same night");
        flock.raid = raid(1.8e9 + 86_400.0, 0, Guard::Shepherd);
        let next = Alert::raid(&flock, "wolf").unwrap();
        assert_eq!(next.text, "Repoussés par : berger. Ils éviteront l'endroit pendant 12 jours.");
        assert!(unheard(&nav, vec![next]).is_some());
    }

    #[test]
    fn one_alert_whatever_the_number() {
        let alert = |worry, n| Alert::new(worry, n, String::new(), Go::Pile(0));
        assert_eq!(alert(Worry::Leaking, 1).title, "Un toit prend l'eau");
        assert_eq!(alert(Worry::Leaking, 3).title, "Trois toits prennent l'eau");
        assert_eq!(alert(Worry::Closed, 25).title, "25 bâtiments sont fermés");
        assert_eq!(worst_of(2, "Forge".into(), 12.6), "Le pire : Forge, état 12 sur 100.");

        let mut nav = Nav::default();
        let all = |n| vec![alert(Worry::Leaking, n), alert(Worry::Food, 9)];
        assert!(unheard(&nav, all(2)).is_some());
        nav.heard.insert(Worry::Leaking, 2);
        assert!(unheard(&nav, all(2)).is_none(), "food is told in the lists only");
        assert!(unheard(&nav, all(3)).is_some());
    }
}
