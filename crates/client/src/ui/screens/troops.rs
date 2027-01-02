//! The groups that people fight in, among the screens of the people: who is in which, and who leads.

use std::collections::HashMap;

use bevy::prelude::*;
use shared::EquipmentSlotEnum::MainHand;
use shared::people::settings::ADULT_AGE;
use shared::protocol::combat::{SetTroopMsg, Troop};

use super::facts::{Facts, Person};
use super::frame::*;
use super::orders::Order;
use super::todo::face;
use super::{Go, Group, Kit};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

#[derive(Clone, PartialEq, Default)]
pub struct Muster {
    pub troops: Vec<Troop>,
    /// The one being made; a new one after the last.
    pub chosen: usize,
    /// What each holds.
    pub arms: HashMap<u64, String>,
}

/// A change to a group, or to a new one without a number.
#[derive(Clone, Copy, PartialEq)]
pub enum Change {
    /// In or out.
    Toggle(u64),
    Lead(u64),
    /// Everyone who has no group.
    TheRest,
    End,
}

pub(super) fn read(facts: &Facts, troops: &[Troop], chosen: usize) -> Muster {
    let lord = facts.player.lord.as_ref().and_then(|lord| facts.stock.get_inventory(lord.id));
    let held = lord.into_iter().flatten().filter_map(|item| {
        let (id, _) = item.worn.filter(|(_, slot)| *slot == MainHand)?;
        Some((id, facts.item(item.item_id)))
    });
    Muster { troops: troops.to_vec(), chosen: chosen.min(troops.len()), arms: held.collect() }
}

/// The group as it would be after the change.
pub(super) fn changed(troops: &[Troop], people: &[Person], id: Option<u64>, change: Change) -> SetTroopMsg {
    let now = troops.iter().find(|troop| Some(troop.id) == id);
    let mut members = now.map_or_else(Vec::new, |troop| troop.members.clone());
    let mut officer = now.and_then(|troop| troop.officer);
    match change {
        Change::Toggle(one) if members.contains(&one) => members.retain(|id| *id != one),
        Change::Toggle(one) => members.push(one),
        Change::Lead(one) => officer = Some(one).filter(|one| members.contains(one)),
        Change::TheRest => {
            let free = |one: &&Person| can_fight(one) && !troops.iter().any(|troop| troop.members.contains(&one.id));
            members.extend(people.iter().filter(free).map(|one| one.id));
        }
        Change::End => members.clear(),
    }
    // A new group is led by the first who joins it.
    let officer = officer.filter(|one| members.contains(one)).or(members.first().copied().filter(|_| now.is_none()));
    SetTroopMsg { id, officer, members }
}

/// A child stays home, and the lord leads them all. The state of the people of others is not known.
fn can_fight(one: &Person) -> bool {
    !one.lord && one.state.as_ref().is_some_and(|state| state.age >= ADULT_AGE as i32)
}

fn count(people: usize) -> String {
    if people == 1 { Key::OnePerson.into() } else { Key::PeopleCount.with(people) }
}

impl Muster {
    fn now(&self) -> Option<&Troop> {
        self.troops.get(self.chosen)
    }

    fn name(&self, people: &[Person], i: usize) -> String {
        let officer = self.troops[i].officer.and_then(|id| people.iter().find(|one| one.id == id));
        match officer {
            Some(one) => one.first_name.clone(),
            None => Key::TroopNumber.with(i + 1),
        }
    }

    pub(super) fn draw(
        &self,
        p: &mut ChildSpawnerCommands,
        kit: &mut Kit,
        theme: &Theme,
        people: &[Person],
        tabs: impl Fn(&mut ChildSpawnerCommands),
    ) {
        columns(p).with_children(|p| {
            p.spawn(Node { width: px(330), flex_shrink: 0.0, ..column(8.0) }).with_children(|p| {
                tabs(p);
                scroll_list(p, "troops").with_children(|p| {
                    for (i, troop) in self.troops.iter().enumerate() {
                        line(p, i == self.chosen, 60.0).insert(Go::Tab(Group::Troop, i)).with_children(|p| {
                            let first = troop.officer.or(troop.members.first().copied());
                            if let Some(one) = first.and_then(|id| people.iter().find(|one| one.id == id)) {
                                face(p, kit, one);
                            }
                            two_lines(p, theme, self.name(people, i), count(troop.members.len()));
                        });
                    }
                });
                let look = if self.now().is_none() { ButtonLook::Active } else { ButtonLook::Quiet };
                button(p, theme, look, Some("plus"), Key::NewTroop.fr(), 0.0)
                    .insert(Go::Tab(Group::Troop, self.troops.len()));
            });
            main(p).with_children(|p| self.detail(p, kit, theme, people));
        });
    }

    fn detail(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, people: &[Person]) {
        let now = self.now();
        let id = now.map(|troop| troop.id);
        let title = match now {
            Some(_) => Key::TroopOf.with(self.name(people, self.chosen)),
            None => Key::NewTroop.into(),
        };
        p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|p| {
            p.spawn(theme.title(title, theme::TITLE));
            spacer(p);
            button(p, theme, ButtonLook::Quiet, Some("tous"), Key::EveryoneElse.fr(), 0.0)
                .insert(Order::Troop(id, Change::TheRest));
            if let Some(troop) = now {
                button(p, theme, ButtonLook::Quiet, None, Key::EndTroop.fr(), 0.0)
                    .insert(Order::Troop(id, Change::End));
                button(p, theme, ButtonLook::Main, Some("bottes"), Key::SendTroop.fr(), 0.0)
                    .insert(Go::March(troop.members.clone()));
            }
        });
        // Always a line there: the list must not move under the pointer.
        note(p, theme, if now.is_none() { Key::NoTroopYet } else { Key::TouchToChange });
        scroll_list(p, "troop").with_children(|p| {
            for person in people.iter().filter(|one| can_fight(one)) {
                let inside = now.is_some_and(|troop| troop.members.contains(&person.id));
                let leads = now.is_some_and(|troop| troop.officer == Some(person.id));
                let theirs = self.troops.iter().position(|troop| troop.members.contains(&person.id));
                line(p, inside, 50.0).insert(Order::Troop(id, Change::Toggle(person.id))).with_children(|p| {
                    let ink = if inside { theme::GOOD } else { theme::LINE_STRONG };
                    p.spawn(theme.icon(if inside { "ok" } else { "plus" }, 17.0, ink));
                    face(p, kit, person);
                    two_lines(p, theme, person.name.clone(), person.job_name());
                    let width = |width| Node { width: px(width), flex_shrink: 0.0, ..row(6.0) };
                    let arms = self.arms.get(&person.id).cloned().unwrap_or_else(|| Key::BareHands.into());
                    p.spawn(width(160.0)).with_child(theme.text(arms, theme::MUTED));
                    let presence = person.state.as_ref().map_or_else(|| Key::Unknown.into(), |one| one.stats.presence.to_string());
                    p.spawn((width(56.0), Interaction::default(), Tooltip(Key::Presence.into()))).with_children(|p| {
                        p.spawn(theme.icon("pers", 15.0, theme::MUTED));
                        p.spawn(theme.bold(presence, 15.0, theme::TEXT));
                    });
                    p.spawn(width(150.0)).with_children(|p| {
                        let group = theirs.map_or_else(|| Key::WithoutTroop.into(), |i| Key::TroopOf.with(self.name(people, i)));
                        p.spawn(theme.text(group, theme::MUTED));
                    });
                    p.spawn(width(126.0)).with_children(|p| {
                        if inside {
                            let look = if leads { ButtonLook::Active } else { ButtonLook::Quiet };
                            button(p, theme, look, Some("couronne"), Key::TheirOfficer.fr(), 1.0)
                                .insert((Order::Troop(id, Change::Lead(person.id)), Tooltip(Key::MakeOfficer.into())));
                        }
                    });
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_changes_one_person_at_a_time() {
        let troops = [Troop { id: 7, officer: Some(1), members: vec![1, 2] }];
        let after = |id, change| changed(&troops, &[], id, change);
        assert_eq!(after(None, Change::Toggle(5)), SetTroopMsg { id: None, officer: Some(5), members: vec![5] });
        assert_eq!(after(Some(7), Change::Toggle(1)), SetTroopMsg { id: Some(7), officer: None, members: vec![2] });
        assert_eq!(after(Some(7), Change::Lead(2)).officer, Some(2));
        assert_eq!(after(Some(7), Change::Lead(9)).officer, None);
        assert!(after(Some(7), Change::End).members.is_empty());
    }
}
