//! The orders under way and what the domain keeps.

use std::collections::BTreeSet;

use bevy::prelude::*;
use shared::BuildingTypeEnum;
use shared::goods::stars;
use shared::grid::GridCell;

use super::facts::{Facts, Task};
use super::frame::*;
use super::object::{Object, lost_soon, object};
use super::person::link;
use super::sheet::time_left;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const ORDERS: [f32; 4] = [330.0, 150.0, 210.0, 200.0];
const STORES: [(Key, f32); 6] = [
    (Key::Matter, 210.0),
    (Key::InReserve, 110.0),
    (Key::Quality, 115.0),
    (Key::State, 115.0),
    (Key::KeepsFor, 125.0),
    (Key::Where, 100.0),
];

/// The tab of what the domain keeps.
pub const RESERVES: usize = 1;

#[derive(PartialEq)]
pub struct Production {
    pub tab: usize,
    /// As a list, rather than by person.
    pub listed: bool,
    pub sort: usize,
    pub tasks: Vec<Task>,
    /// The number of the pile shown.
    pub open: u64,
    pub stores: Vec<Store>,
    /// How long the domain can eat.
    pub reserves: Option<String>,
}

/// What someone carries, or what a farm keeps.
#[derive(PartialEq)]
pub struct Store {
    /// The farm it is in.
    pub farm: Option<GridCell>,
    pub id: u64,
    pub name: String,
    pub face: Handle<Image>,
    pub items: Vec<Object>,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Production>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Production && *overlay.get() != Overlay::Events;
    let screen = open.then(|| Production {
        tab: nav.at(Group::Production),
        listed: nav.at(Group::Stores) == 1,
        sort: nav.at(Group::Sort),
        tasks: facts.tasks(),
        open: nav.at(Group::Pile) as u64,
        stores: stores(&facts),
        reserves: facts.reserves(),
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

fn stores(facts: &Facts) -> Vec<Store> {
    let people = facts.people();
    let all = people.iter().flat_map(|person| {
        let piles = facts.stock.get_inventory(person.id).map_or(&[][..], Vec::as_slice);
        // On them, then in their farms.
        let places: BTreeSet<_> = piles.iter().map(|pile| pile.stored.map(|cell| (cell.q, cell.r))).collect();
        let people = &people;
        places.into_iter().map(move |place| {
            let farm = place.map(|(q, r)| GridCell { q, r });
            let here = piles.iter().filter(|pile| pile.stored == farm);
            let mut items: Vec<_> = here.map(|pile| object(facts, people, Some(person), pile)).collect();
            items.sort_by(|a, b| a.name.cmp(&b.name).then(b.quality.total_cmp(&a.quality)));
            let house = farm.and_then(|_| facts.building_image(BuildingTypeEnum::Ferme));
            Store {
                farm,
                id: person.id,
                name: farm.map_or(person.first_name.clone(), |cell| facts.place(&cell)),
                face: house.unwrap_or(person.face.clone()),
                items,
            }
        })
    });
    all.collect()
}

/// Words side by side, only one of them chosen.
pub fn words(p: &mut ChildSpawnerCommands, theme: &Theme, group: Group, all: &[Key], at: usize) {
    for (i, word) in all.iter().enumerate() {
        let look = if i == at {
            ButtonLook::Active
        } else {
            ButtonLook::Quiet
        };
        button(p, theme, look, None, word.fr(), 0.0).insert(Go::Tab(group, i));
    }
}

impl Region for Production {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        wide(p, kit).with_children(|p| {
            columns(p).with_children(|p| {
                main(p).with_children(|p| {
                    p.spawn(row(6.0)).with_children(|p| {
                        let tabs = [Key::Orders, Key::Reserves];
                        words(p, &theme, Group::Production, &tabs, self.tab);
                        if self.tab == 1 {
                            spacer(p);
                            let ways = [Key::ByPerson, Key::List];
                            words(p, &theme, Group::Stores, &ways, self.listed as usize);
                        }
                    });
                    if let Some(time) = self.reserves.as_ref().filter(|_| self.tab == RESERVES) {
                        p.spawn(row(8.0)).with_children(|p| {
                            p.spawn(theme.icon("pain", 18.0, theme::TEXT));
                            p.spawn(theme.bold(Key::ReservesLast.with(time), 16.0, theme::TEXT));
                            p.spawn(theme.text(Key::ReservesCount, theme::MUTED));
                        });
                    }
                    let soon = lost_soon(self.stores.iter().flat_map(|store| &store.items));
                    if let Some(words) = soon.filter(|_| self.tab == RESERVES) {
                        p.spawn(row(8.0)).with_children(|p| {
                            p.spawn(theme.icon("alerte", 18.0, theme::BAD));
                            p.spawn(theme.bold(Key::LostSoon.with(words), 15.0, theme::BAD));
                        });
                    }
                    match (self.tab, self.listed) {
                        (0, _) => self.orders(p, kit, &theme),
                        (_, false) => self.by_person(p, kit, &theme),
                        (_, true) => self.list(p, &theme),
                    }
                    if self.tab == 1 {
                        note(p, &theme, Key::ReservesLater);
                    }
                });
                if self.tab == 0 {
                    block(p, 360.0).with_children(|p| {
                        p.spawn(theme.title(Key::WillLack, 23.0));
                        note(p, &theme, Key::WillLackLater);
                        rule(p);
                        p.spawn(theme.title(Key::AlwaysKeep, 23.0));
                        note(p, &theme, Key::AlwaysKeepLater);
                    });
                } else if let Some(pile) = self.shown() {
                    block(p, 360.0).with_children(|p| pile.sheet(p, &theme));
                }
            });
        });
    }
}

impl Production {
    /// The pile chosen, or the first one.
    fn shown(&self) -> Option<&Object> {
        let mut piles = self.stores.iter().flat_map(|store| &store.items);
        piles.clone().find(|pile| pile.id == self.open).or(piles.next())
    }

    fn orders(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        well(
            p,
            Node {
                height: px(theme::TARGET),
                flex_shrink: 0.0,
                padding: px(8).horizontal(),
                ..row(0.0)
            },
        )
        .with_children(|p| {
            for (icon, width) in ["production", "pers", "maison", "sablier"]
                .into_iter()
                .zip(ORDERS)
            {
                cell(p, width).with_child(theme.icon(icon, 16.0, theme::MUTED));
            }
        });
        if self.tasks.is_empty() {
            note(p, theme, Key::NothingToDo);
        }
        scroll_list(p, "orders").with_children(|p| {
            for task in &self.tasks {
                table_row(p)
                    .insert(Node {
                        height: px(50),
                        flex_shrink: 0.0,
                        padding: px(8).horizontal(),
                        border: px(1).bottom(),
                        ..row(0.0)
                    })
                    .with_children(|p| {
                        cell(p, ORDERS[0]).with_children(|p| {
                            p.spawn(theme.icon(task.icon, 22.0, theme::TEXT));
                            p.spawn(theme.bold(task.name.clone(), 15.0, theme::TEXT));
                        });
                        cell(p, ORDERS[1]).with_children(|p| {
                            for (id, face) in task.people.iter().take(3) {
                                let face = Token {
                                    image: Some(face.clone()),
                                    ..default()
                                };
                                token(p, &mut kit.tokens, face, vec2(32.0, 37.0))
                                    .insert((Button, Go::Detail(*id)));
                            }
                        });
                        cell(p, ORDERS[2]).with_children(|p| {
                            let place = theme.text(task.place.clone(), theme::TEXT);
                            link(p, place, Go::Cell(task.cell));
                        });
                        cell(p, ORDERS[3]).with_children(|p| {
                            gauge(p, task.done as f32 / 100.0, theme::GOOD).insert(Node {
                                height: px(6),
                                width: px(100),
                                ..default()
                            });
                            time_left(p, theme, &task.end);
                        });
                    });
            }
        });
        note(p, theme, Key::NewOrder);
    }

    fn by_person(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        if self.stores.is_empty() {
            note(p, theme, Key::NothingCarried);
        }
        let shown = self.shown().map(|pile| pile.id);
        scroll_list(p, "stores").with_children(|p| {
            for store in &self.stores {
                let node = Node {
                    margin: px(8).bottom(),
                    padding: px(12).all(),
                    flex_shrink: 0.0,
                    align_items: AlignItems::Start,
                    ..row(16.0)
                };
                well(p, node).with_children(|p| {
                    let face = Token {
                        image: Some(store.face.clone()),
                        ..default()
                    };
                    token(p, &mut kit.tokens, face, vec2(47.0, 54.0)).insert((
                        Button,
                        store.farm.map_or(Go::Detail(store.id), Go::Cell),
                        Tooltip(store.name.clone()),
                    ));
                    p.spawn(Node {
                        flex_grow: 1.0,
                        flex_basis: px(0),
                        flex_wrap: FlexWrap::Wrap,
                        row_gap: px(10),
                        align_items: AlignItems::Start,
                        ..row(10.0)
                    })
                    .with_children(|p| {
                        for item in &store.items {
                            let go = Go::Tab(Group::Pile, item.id as usize);
                            item.tile(p, theme, shown == Some(item.id), go);
                        }
                    });
                });
            }
        });
    }

    fn list(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(column(0.0)).with_children(|p| {
            let titles = STORES.map(|(key, width)| (key.fr(), width));
            table_header(p, theme, &titles, self.sort, |i| Go::Tab(Group::Sort, i));
        });
        let mut items: Vec<_> = self
            .stores
            .iter()
            .flat_map(|store| store.items.iter().map(move |item| (store, item)))
            .collect();
        // What has none comes last.
        let worst = |a: Option<f32>, b: Option<f32>| {
            a.unwrap_or(f32::MAX).total_cmp(&b.unwrap_or(f32::MAX))
        };
        items.sort_by(|(a_store, a), (b_store, b)| {
            let by = match self.sort {
                1 => b.quantity.cmp(&a.quantity),
                2 => b.quality.total_cmp(&a.quality),
                3 => worst(a.state(), b.state()),
                4 => worst(a.fresh.map(|(_, days)| days), b.fresh.map(|(_, days)| days)),
                5 => a_store.name.cmp(&b_store.name),
                _ => std::cmp::Ordering::Equal,
            };
            by.then(a.name.cmp(&b.name))
        });
        scroll_list(p, "store list").with_children(|p| {
            for (store, item) in items {
                table_row(p).with_children(|p| {
                    let widths = STORES.map(|column| column.1);
                    cell(p, widths[0]).with_children(|p| {
                        let name = theme.bold(item.name.clone(), 15.0, theme::TEXT);
                        link(p, name, Go::Tab(Group::Pile, item.id as usize));
                    });
                    cell(p, widths[1])
                        .with_child(theme.text(text::number(item.quantity), theme::TEXT));
                    cell(p, widths[2]).with_children(|p| {
                        level(p, theme, Scale::Quality, stars(item.quality));
                    });
                    cell(p, widths[3]).with_children(|p| {
                        if let Some(state) = item.state() {
                            level(p, theme, Scale::State, stars(state));
                        }
                    });
                    cell(p, widths[4]).with_children(|p| item.keeps_line(p, theme));
                    cell(p, widths[5]).with_children(|p| {
                        let name = theme.text(store.name.clone(), theme::TEXT);
                        link(p, name, store.farm.map_or(Go::Detail(store.id), Go::Cell));
                    });
                });
            }
        });
    }
}
