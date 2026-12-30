//! The region: the map seen from further away, with one subject at a time.

use bevy::prelude::*;

use super::frame::*;
use super::{Drawn, Go, Group, Kit, Nav, Region, at, show};
use crate::state::resources::CurrentOrganization;
use crate::states::Overlay;
use crate::ui::text::{self, Key};
use crate::ui::theme;
use crate::ui::widgets::*;

const TABS: [(&str, Key, Key); 4] = [
    ("route", Key::Roads, Key::RoadsLater),
    ("chariot", Key::Trade, Key::TradeLater),
    ("flanc", Key::Alliances, Key::AlliancesLater),
    ("drapeau", Key::Territory, Key::TerritoryLater),
];

#[derive(PartialEq)]
pub struct RegionPanel {
    pub tab: usize,
    /// Name, kind, people and room of the domain in the middle of the screen.
    pub domain: Option<(String, &'static str, i32, i32)>,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<RegionPanel>)>,
    nav: Res<Nav>,
    overlay: Res<State<Overlay>>,
    center: Res<CurrentOrganization>,
) {
    let region = (*overlay.get() == Overlay::Region).then(|| RegionPanel {
        tab: nav.at(Group::Region),
        domain: center.organization.as_ref().map(|domain| {
            (
                domain.name.clone(),
                text::organization(domain.organization_type),
                domain.population,
                domain.population_capacity,
            )
        }),
    });
    show(&mut commands, &mut kit, &drawn, region);
}

impl Region for RegionPanel {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        p.spawn((at(12.0, 71.0, row(8.0)), Pickable::IGNORE))
            .with_children(|p| {
                button(p, &theme, ButtonLook::Map, Some("maison"), "", 0.0)
                    .insert((Go::Side(Overlay::Region), Tooltip(Key::BackToTown.into())));
                for (i, (icon, word, _)) in TABS.iter().enumerate() {
                    let look = if i == self.tab {
                        ButtonLook::Active
                    } else {
                        ButtonLook::Map
                    };
                    button(p, &theme, look, Some(icon), word.fr(), 0.0)
                        .insert(Go::Tab(Group::Region, i));
                }
            });
        let (icon, title, later) = TABS[self.tab.min(3)];
        side(p, kit).with_children(|p| {
            p.spawn(row(12.0)).with_children(|p| {
                p.spawn(theme.icon(icon, 30.0, theme::TEXT));
                p.spawn(theme.title(title, theme::TITLE));
                spacer(p);
                close_button(p, &theme).insert(Go::Side(Overlay::Region));
            });
            if title == Key::Territory {
                heading(p, &theme, "place", Key::MiddleOfScreen);
                match &self.domain {
                    Some((name, kind, people, room)) => {
                        p.spawn(theme.title(name.clone(), 23.0));
                        p.spawn(theme.text(*kind, theme::MUTED));
                        let people = format!("{people} / {room}");
                        fact(p, &theme, Some("gens"), Key::Population, people);
                    }
                    None => {
                        p.spawn(theme.title(Key::WildLand, 23.0));
                    }
                }
            }
            note(p, &theme, later);
        });
    }
}
