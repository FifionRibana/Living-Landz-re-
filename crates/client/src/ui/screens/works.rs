//! Works: streets, houses, fields, the enlarging of the domain, and later repairs.

use bevy::prelude::*;
use shared::grid::{GridCell, GridConfig};
use shared::territory::{Wanted, along, cut_off, lay, Refusal};

use super::alerts::alone_percent;
use super::extend::{self, Extend};
use super::facts::Facts;
use super::fields::Fields;
use super::frame::*;
use super::orders::Order;
use super::places::verdict;
use super::sheet::{HOMES, Offer, build_offer, costs, picture, time_left};
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::grid::resources::{RoadPreview, SelectedHexes};
use crate::states::Overlay;
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

const TABS: [(&str, Key); 5] = [
    ("route", Key::Streets),
    ("maison", Key::Homes),
    ("epi", Key::Fields),
    ("monte", Key::Extend),
    ("marteau", Key::Repair),
];
/// The tab where streets are drawn.
pub const STREETS: usize = 0;
pub const HOMES_TAB: usize = 1;
pub const FIELDS: usize = 2;
pub const EXTEND: usize = 3;

#[derive(PartialEq)]
pub struct Works {
    pub tab: usize,
    /// Pieces of the street drawn, and its length in metres.
    pub street: Option<(usize, u32)>,
    /// Why the street drawn can't be built.
    pub stopped: Option<String>,
    /// How many buildings would have no street without the one already there between its two ends.
    pub there: Option<usize>,
    /// The street drawn is no shorter than that one.
    pub useless: bool,
    pub home: usize,
    pub homes: Vec<Offer>,
    /// Whether the home can be built on the chosen cell, or why not.
    pub free: Option<Result<(), String>>,
    pub sites: usize,
    pub fields: Fields,
    pub extend: Extend,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Works>)>,
    facts: Facts,
    nav: Res<Nav>,
    overlay: Res<State<Overlay>>,
    selected: Res<SelectedHexes>,
    road: Res<RoadPreview>,
    grid: Res<GridConfig>,
    fields: Res<Fields>,
) {
    let works = (*overlay.get() == Overlay::Works).then(|| {
        let ground = facts.ground();
        let land = |cell: &GridCell| ground.at(cell);
        let home = facts.game.buildable(HOMES).nth(nav.at(Group::Home));
        let chosen = selected.ids.last().map(GridCell::from_hex);
        let drawn = (road.path.len() > 1).then_some(&road.path);
        let stopped = drawn.and_then(|path| lay(path, &land).err());
        let way = drawn.and_then(|path| along(&ground.pieces, path[0], path[path.len() - 1]));
        Works {
        tab: nav.at(Group::Works),
        stopped: stopped.map(|(cell, why)| why.phrase(facts.domain.other(&cell))),
        useless: drawn.zip(way.as_ref()).is_some_and(|(path, way)| path.len() >= way.len()),
        there: way.map(|way| {
            let built = facts.world.loaded_buildings().filter(|one| facts.domain.ours.contains(&one.base_data.cell));
            let built = built.filter_map(|one| Some((one.base_data.cell, one.to_building_type()?)));
            cut_off(built, &ground.pieces, &way, &land).len()
        }),
        street: (!road.path.is_empty()).then(|| {
            let points = road
                .path
                .iter()
                .map(|c| grid.layout.hex_to_world_pos(c.to_hex()));
            let points: Vec<_> = points.collect();
            let length: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
            (points.len() - 1, length as u32 / 10 * 10)
        }),
        home: nav.at(Group::Home),
        homes: (facts.game.buildable(HOMES))
            .map(|kind| build_offer(&facts, kind))
            .collect(),
        free: chosen.zip(home).map(|(cell, kind)| verdict(&facts, &ground, &grid, &cell, Wanted::Building(kind))),
        sites: facts.tasks().iter().filter(|task| task.is_site()).count(),
        fields: fields.clone(),
        extend: if nav.at(Group::Works) == EXTEND { extend::read(&facts) } else { default() },
        }
    });
    show(&mut commands, &mut kit, &drawn, works);
}

impl Region for Works {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        side(p, kit).with_children(|p| {
            p.spawn(row(0.0)).with_children(|p| {
                let items = TABS.map(|(icon, key)| (icon, key.fr()));
                tabs(p, &theme, &items, self.tab, |i| Go::Tab(Group::Works, i));
                spacer(p);
                close_button(p, &theme).insert(Go::Side(Overlay::Works));
            });
            // What the domain has: the server does not send it yet.
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                ..row(8.0)
            })
            .with_children(|p| {
                for (icon, tip) in [
                    ("planches", Key::Planks),
                    ("pierre", Key::Stone),
                    ("bronze", Key::Metal),
                    ("pieces", Key::Coins),
                ] {
                    p.spawn((
                        row(8.0),
                        Interaction::default(),
                        Tooltip(tip.into()),
                        children![
                            theme.icon(icon, 22.0, theme::TEXT),
                            theme.bold(Key::Unknown, 15.0, theme::TEXT)
                        ],
                    ));
                }
            });
            rule(p);
            match self.tab {
                STREETS => self.streets(p, kit),
                HOMES_TAB => self.homes(p, kit),
                FIELDS => self.fields.draw(p, kit),
                EXTEND => self.extend.draw(p, kit),
                _ => note(p, &theme, Key::RepairLater),
            }
            rule(p);
            p.spawn((
                row(8.0),
                children![
                    theme.icon("marteau", 15.0, theme::TEXT),
                    theme.text(Key::SitesUnderWay.with(self.sites), theme::TEXT)
                ],
            ));
        });
    }
}

impl Works {
    fn streets(&self, p: &mut ChildSpawnerCommands, kit: &Kit) {
        let theme = &kit.theme;
        note(p, theme, Key::HowToDraw);
        p.spawn(theme.title(Key::Street, 23.0));
        match self.street {
            Some((pieces, length)) => {
                fact(p, theme, Some("route"), Key::Pieces, pieces.to_string());
                fact(
                    p,
                    theme,
                    Some("equerre"),
                    Key::Length,
                    format!("{length} m"),
                );
            }
            None => {
                note(p, theme, Key::NoStreet);
                note(p, theme, Key::WhereStreets);
            }
        }
        if let Some(why) = &self.stopped {
            p.spawn(theme.bold(why.clone(), 15.0, theme::BAD));
        }
        if let Some(lost) = self.there {
            p.spawn(theme.text(Key::StreetThere, theme::TEXT));
            let percent = alone_percent();
            let (words, ink) = match lost {
                0 => (Key::NobodyCutOff.into(), theme::MUTED),
                1 => (Key::OneCutOff.with(percent), theme::BAD),
                n => (Key::ManyCutOff.with(n).replacen("{}", &percent.to_string(), 1), theme::BAD),
            };
            p.spawn(theme.text(words, ink));
            let word = if lost == 0 { Key::EraseStreet } else { Key::EraseAnyway };
            button(p, theme, ButtonLook::Quiet, Some("decombres"), word.fr(), 0.0).insert(Order::EraseStreet);
        }
        note(p, theme, Key::PavingLater);
        if let Some((pieces, _)) = self.street {
            p.spawn(row(6.0)).with_children(|p| {
                if pieces > 0 && self.stopped.is_none() && !self.useless {
                    let word = Key::BuildStreet.fr();
                    button(p, theme, ButtonLook::Main, None, word, 1.6).insert(Order::Street);
                }
                button(p, theme, ButtonLook::Quiet, None, Key::DropDrawing.fr(), 1.0).insert(Go::Erase);
            });
        }
    }

    fn homes(&self, p: &mut ChildSpawnerCommands, kit: &Kit) {
        let theme = &kit.theme;
        for (i, home) in self.homes.iter().enumerate() {
            line(p, i == self.home, 52.0)
                .insert(Go::Tab(Group::Home, i))
                .with_children(|p| {
                    home.title(p, theme, "maison");
                });
        }
        let Some(home) = self.homes.get(self.home) else {
            return;
        };
        if let Some(time) = &home.time {
            time_left(p, theme, time);
        }
        costs(p, theme, &home.costs);
        if let Some(rank) = home.locked {
            p.spawn(theme.bold(Refusal::Rank(rank).phrase(""), 15.0, theme::BAD));
        } else if let Some(Err(why)) = &self.free {
            p.spawn(theme.bold(why.clone(), 15.0, theme::BAD));
        }
        if self.free == Some(Ok(())) {
            p.spawn(row(0.0)).with_children(|p| {
                let word = Key::BuildThenNext.fr();
                button(p, theme, ButtonLook::Main, None, word, 1.0).insert(home.order);
            });
        } else {
            note(p, theme, Key::TouchFreeCell);
        }
        note(p, theme, Key::ShapesLater);
    }
}
