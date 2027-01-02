//! The animals of a building, in its sheet: how many are left, what keeps the wild ones away, and
//! what each protection would bring.

use bevy::prelude::*;
use shared::grid::GridCell;
use shared::protocol::messages::Protection;
use shared::wildlife::{FENCE_WOOD, Flock, FlockView, Guard};

use super::facts::Facts;
use super::frame::{fact, note};
use super::orders::Order;
use super::sheet::{Cost, cost, price, slot};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

#[derive(Clone, PartialEq)]
pub struct FlockSheet {
    pub view: FlockView,
    /// What a fence takes.
    pub fence: Option<Cost>,
}

pub fn read(facts: &Facts, cell: &GridCell) -> Option<FlockSheet> {
    let view = facts.flocks.0.iter().find(|flock| flock.cell == *cell)?.clone();
    Some(FlockSheet { view, fence: facts.wood().map(|wood| cost(facts, wood, FENCE_WOOD, 0.0)) })
}

/// What an attack by its first enemy comes to: "45 % des attaques passent, 2 j de répit".
pub fn effect(kind: Flock, guard: Guard) -> String {
    let risk = (kind.risk(kind.enemy(), guard) * 100.0).round();
    let passes = if risk == 0.0 { Key::NoneSucceeds.into() } else { Key::AttackSucceeds.with(risk) };
    format!("{passes}, {}", Key::ThenRespite.with(text::decimal(kind.respite_days(guard))))
}

pub fn guard_name(guard: Guard) -> Key {
    match guard {
        Guard::OpenFlock => Key::NothingGuards,
        Guard::Fence => Key::Fence,
        Guard::Dog => Key::Dog,
        Guard::Shepherd => Key::Shepherd,
        Guard::ShepherdAndDog => Key::ShepherdAndDog,
        Guard::Shed => Key::BringIn,
    }
}

impl FlockSheet {
    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let FlockView { kind, count, fenced, shepherd, indoors, .. } = self.view;
        let (icon, name) = match kind {
            Flock::Sheep => ("mouton", Key::Sheep),
            Flock::Hens => ("maison", Key::Hens),
            Flock::Hives => ("maison", Key::Hives),
        };
        fact(p, theme, Some(icon), name, Key::OutOf.with(count).replacen("{}", &kind.full().to_string(), 1));
        if kind == Flock::Hives {
            note(p, theme, Key::HivesUnguarded);
            return;
        }
        let now = self.view.guard(true);
        p.spawn(theme.bold(Key::AtRisk.with(guard_name(now).fr().to_lowercase()), 15.0, theme::TEXT));
        p.spawn(theme.text(effect(kind, now), theme::MUTED));
        let fence = (!fenced).then_some(Order::Protect(Protection::FenceFlock));
        let inside = (shepherd || indoors).then_some(Order::Protect(Protection::Indoors(!indoors)));
        for (icon, guard, order, state) in [
            ("planches", Guard::Fence, fence, if fenced { Some(Key::InPlace) } else { None }),
            ("chien", Guard::Dog, None, Some(Key::NoDogYet)),
            ("gens", Guard::Shepherd, None, Some(if shepherd { Key::InPlace } else { Key::SendSomeone })),
            ("nuit", Guard::Shed, inside, Some(match (shepherd, indoors) {
                (true, true) => Key::InPlace,
                (true, false) => Key::StartNow,
                (false, _) => Key::NeedsShepherd,
            })),
        ] {
            let mut line = slot(p, theme, None, |p| {
                p.spawn(theme.icon(icon, 22.0, theme::TEXT));
                p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(-1.0) }).with_children(|p| {
                    p.spawn(row(8.0)).with_children(|p| {
                        p.spawn(theme.bold(guard_name(guard), 15.0, theme::TEXT));
                        super::frame::spacer(p);
                        match state {
                            Some(Key::InPlace) => drop(p.spawn(theme.bold(Key::InPlace, 15.0, theme::GOOD))),
                            Some(state) => drop(p.spawn(theme.text(state, theme::MUTED))),
                            None => price(p, theme, &self.fence),
                        }
                    });
                    p.spawn(theme.text(effect(kind, guard), theme::MUTED));
                });
            });
            if let Some(order) = order {
                line.insert((Button, Hover(theme::WELL, theme::LINE), order));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_protection_says_what_it_brings() {
        assert_eq!(effect(Flock::Sheep, Guard::Shed), "Aucune attaque ne passe, 14 j de répit");
        let words = [Guard::OpenFlock, Guard::Fence, Guard::Shepherd].map(|guard| effect(Flock::Sheep, guard));
        assert!(words.iter().all(|one| one.contains("% des attaques passent")) && words[0] != words[1]);
    }
}
