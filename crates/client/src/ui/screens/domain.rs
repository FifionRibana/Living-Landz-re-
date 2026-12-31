//! The domain: its summary, buildings, money, offices, emblem and power.

use bevy::prelude::*;
use shared::{OrganizationType, UpkeepRule};
use shared::goods::stars;
use shared::grid::GridCell;

use super::facts::Facts;
use super::frame::*;
use super::orders::Order;
use super::person::link;
use super::sheet::picture;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const TABS: [(&str, Key); 6] = [
    ("maison", Key::Summary),
    ("liste", Key::Buildings),
    ("pieces", Key::Money),
    ("sceau", Key::Offices),
    ("blason", Key::Emblem),
    ("couronne", Key::Power),
];

/// From the smallest place to the largest.
const RANKS: [(OrganizationType, Key); 4] = [
    (OrganizationType::Hamlet, Key::Hamlet),
    (OrganizationType::Village, Key::Village),
    (OrganizationType::Town, Key::Town),
    (OrganizationType::City, Key::City),
];

const COLUMNS: [(Key, f32); 8] = [
    (Key::Building, 290.0),
    (Key::Quality, 158.0),
    (Key::State, 145.0),
    (Key::Mood_, 108.0),
    (Key::Lines, 157.0),
    (Key::People, 109.0),
    (Key::Reserve, 145.0),
    (Key::Upkeep, 80.0),
];

/// The conditions under which things are repaired, as the player may choose. 0 for never.
const REPAIR_BELOW: [f32; 4] = [0.0, 30.0, 50.0, 70.0];
const UPKEEP_BELOW: [f32; 4] = [0.0, 50.0, 70.0, 85.0];

#[derive(PartialEq)]
pub struct DomainScreen {
    pub tab: usize,
    pub sort: usize,
    pub dissolving: bool,
    pub domain: Option<Domain>,
    pub busy: usize,
    pub free: usize,
    pub buildings: Vec<Building>,
}

#[derive(PartialEq)]
pub struct Domain {
    pub name: String,
    pub kind: OrganizationType,
    pub emblem: Option<Handle<Image>>,
    pub people: i32,
    pub room: i32,
    pub named: i32,
    pub upkeep: UpkeepRule,
    pub to_repair: Option<usize>,
}

#[derive(PartialEq)]
pub struct Building {
    pub cell: GridCell,
    pub name: String,
    pub image: Option<Handle<Image>>,
    pub quality: f32,
    pub state: f32,
    /// Busy lines, and all of them.
    pub lines: (usize, usize),
    pub people: usize,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<DomainScreen>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Domain && *overlay.get() != Overlay::Events;
    let screen = open.then(|| {
        let people = facts.people();
        let free = people.iter().filter(|person| person.task.is_none()).count();
        DomainScreen {
            tab: nav.at(Group::Domain),
            sort: nav.at(Group::Sort),
            dissolving: nav.at(Group::Dissolve) == 1,
            domain: facts.player.organization.as_ref().map(|domain| Domain {
                name: domain.name.clone(),
                kind: domain.organization_type,
                emblem: domain
                    .emblem_url
                    .as_deref()
                    .map(|path| kit.theme.image(path)),
                people: domain.population,
                room: domain.population_capacity,
                named: domain.named_unit_count,
                upkeep: domain.upkeep,
                to_repair: facts.stock.worn_buildings.as_ref().map(Vec::len),
            }),
            busy: people.len() - free,
            free,
            buildings: buildings(&facts, nav.at(Group::Sort)),
        }
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

/// Those the client has loaded. The server does not say yet whose they are.
fn buildings(facts: &Facts, sort: usize) -> Vec<Building> {
    let (tasks, people) = (facts.tasks(), facts.people());
    let mut all: Vec<_> = facts
        .world
        .loaded_buildings()
        .filter_map(|building| {
            let base = &building.base_data;
            let kind = facts.building(&base.cell)?;
            let busy = tasks.iter().filter(|task| task.cell == base.cell && !task.is_site()).count();
            let lines = building.production_lines();
            Some(Building {
                cell: base.cell,
                name: facts.building_name(kind),
                image: facts.building_image(kind),
                quality: stars(base.quality),
                state: stars(base.condition),
                lines: (busy.min(lines), lines),
                people: people
                    .iter()
                    .filter(|person| person.cell == base.cell)
                    .count(),
            })
        })
        .collect();
    all.sort_by(|a, b| {
        let by = match sort {
            1 => b.quality.total_cmp(&a.quality),
            2 => a.state.total_cmp(&b.state),
            4 => b.lines.1.cmp(&a.lines.1),
            5 => b.people.cmp(&a.people),
            _ => std::cmp::Ordering::Equal,
        };
        by.then(a.name.cmp(&b.name))
            .then((a.cell.q, a.cell.r).cmp(&(b.cell.q, b.cell.r)))
    });
    all
}

impl Region for DomainScreen {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        wide(p, kit).with_children(|p| {
            let items = TABS.map(|(icon, key)| (icon, key.fr()));
            tabs(p, &theme, &items, self.tab, |i| Go::Tab(Group::Domain, i));
            match self.tab {
                0 => self.summary(p, &theme),
                1 => self.buildings(p, &theme),
                2 => money(p, &theme),
                3 => offices(p, &theme),
                4 => self.emblem(p, &theme),
                _ => power(p, &theme),
            }
        });
    }
}

impl DomainScreen {
    fn summary(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        columns(p).with_children(|p| {
            block(p, 396.0).with_children(|p| match &self.domain {
                Some(domain) => self.identity(p, theme, domain),
                None => {
                    p.spawn(theme.title(Key::NoDomain, theme::TITLE));
                    note(p, theme, Key::HowToFound);
                }
            });
            main(p).with_children(|p| {
                self.population(p, theme);
                block(p, 0.0).with_children(|p| {
                    heading(p, theme, "pers", Key::Units);
                    p.spawn(row(14.0)).with_children(|p| {
                        for (value, word, color) in [
                            (Some(self.busy), Key::AtWork, theme::GOOD),
                            (Some(self.free), Key::FreeOnes, theme::TEXT),
                            (None, Key::Tired, theme::ACCENT),
                            (None, Key::Hurt, theme::BAD),
                        ] {
                            let value = value.map_or(Key::Unknown.into(), |n| n.to_string());
                            p.spawn((
                                Node {
                                    padding: px(9).left(),
                                    border: px(3).left(),
                                    ..column(-2.0)
                                },
                                BorderColor::all(color),
                                children![
                                    theme.bold(value, 21.0, theme::TEXT),
                                    theme.text(word, theme::TEXT)
                                ],
                            ));
                        }
                    });
                });
                block(p, 0.0).with_children(|p| {
                    heading(p, theme, "maison", Key::Buildings);
                    let to_repair = self.domain.as_ref().and_then(|domain| domain.to_repair);
                    let to_repair = to_repair.map_or(Key::Unknown.into(), |n| n.to_string());
                    fact(p, theme, Some("usure"), Key::ToRepair, to_repair);
                    for (icon, what) in [
                        ("plus", Key::FreeLines),
                        ("alerte", Key::FullReserves),
                    ] {
                        fact(p, theme, Some(icon), what, Key::Unknown);
                    }
                });
            });
            main(p).with_children(|p| {
                for (icon, title, later) in [
                    ("pieces", Key::Money, Key::MoneyLater),
                    ("stock", Key::Shrinking, Key::ShrinkingLater),
                    ("cloche", Key::ToDecide, Key::ToDecideLater),
                    ("sceau", Key::Offices, Key::OfficesLater),
                ] {
                    block(p, 0.0).with_children(|p| {
                        heading(p, theme, icon, title);
                        note(p, theme, later);
                    });
                }
            });
        });
    }

    fn population(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        block(p, 0.0).with_children(|p| {
            heading(p, theme, "gens", Key::Population);
            let Some(domain) = &self.domain else {
                p.spawn(theme.bold(Key::Unknown, 27.0, theme::TEXT));
                return;
            };
            p.spawn(theme.bold(text::number(domain.people), 27.0, theme::TEXT));
            p.spawn(row(8.0)).with_children(|p| {
                p.spawn(theme.icon("maison", 16.0, theme::TEXT));
                let filled = domain.people as f32 / domain.room.max(1) as f32;
                gauge(p, filled, theme::ACCENT).insert(Node {
                    height: px(5),
                    flex_grow: 1.0,
                    ..default()
                });
                let room = format!(
                    "{} / {}",
                    text::number(domain.people),
                    text::number(domain.room)
                );
                p.spawn(theme.bold(room, 15.0, theme::TEXT));
            });
            let left = (domain.room - domain.people).max(0);
            p.spawn(theme.text(Key::RoomLeft.with(left), theme::MUTED));
        });
    }

    fn identity(&self, p: &mut ChildSpawnerCommands, theme: &Theme, domain: &Domain) {
        p.spawn(row(14.0)).with_children(|p| {
            coat(p, theme, &domain.emblem, 62.0);
            p.spawn((
                column(-2.0),
                children![
                    theme.title(domain.name.clone(), theme::TITLE),
                    theme.text(text::organization(domain.kind), theme::MUTED)
                ],
            ));
        });
        let rank = RANKS.iter().position(|(kind, _)| *kind == domain.kind);
        p.spawn(row(4.0)).with_children(|p| {
            for (i, (_, name)) in RANKS.iter().enumerate() {
                let color = match rank {
                    Some(rank) if i < rank => theme::GOOD,
                    Some(rank) if i == rank => theme::ACCENT,
                    _ => theme::LINE_STRONG,
                };
                p.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    align_items: AlignItems::Center,
                    ..column(3.0)
                })
                .with_children(|p| {
                    gauge(p, 1.0, color);
                    p.spawn(theme.text(*name, theme::MUTED));
                });
            }
        });
        if let Some((_, next)) = rank.and_then(|rank| RANKS.get(rank + 1)) {
            let title = Key::ToBecome.with(next.fr().to_lowercase());
            p.spawn(theme.title(title, 21.0));
            let people = text::number(domain.people);
            fact(p, theme, Some("gens"), Key::Inhabitants, people);
            fact(
                p,
                theme,
                Some("pers"),
                Key::NamedUnits,
                domain.named.to_string(),
            );
            note(p, theme, Key::ConditionsLater);
        }
        upkeep(p, theme, domain.upkeep);
        spacer(p);
        if self.dissolving {
            p.spawn(theme.bold(Key::ReallyDissolve, 15.0, theme::TEXT));
            note(p, theme, Key::NoUndo);
            p.spawn(row(6.0)).with_children(|p| {
                button(p, theme, ButtonLook::Quiet, None, Key::Back.fr(), 1.0)
                    .insert(Go::Tab(Group::Dissolve, 0));
                button(p, theme, ButtonLook::Main, None, Key::Dissolve.fr(), 1.0)
                    .insert(Order::Dissolve);
            });
        } else {
            p.spawn(row(0.0)).with_children(|p| {
                button(p, theme, ButtonLook::Quiet, None, Key::Dissolve.fr(), 1.0)
                    .insert(Go::Tab(Group::Dissolve, 1));
            });
        }
    }

    fn buildings(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(column(0.0)).with_children(|p| {
            let titles = COLUMNS.map(|(key, width)| (key.fr(), width));
            table_header(p, theme, &titles, self.sort, |i| Go::Tab(Group::Sort, i));
        });
        scroll_list(p, "buildings").with_children(|p| {
            for building in &self.buildings {
                table_row(p).with_children(|p| {
                    let widths = COLUMNS.map(|column| column.1);
                    cell(p, widths[0]).with_children(|p| {
                        picture(p, theme, &building.image, "maison");
                        let name = theme.bold(building.name.clone(), 15.0, theme::TEXT);
                        link(p, name, Go::Cell(building.cell));
                    });
                    cell(p, widths[1]).with_children(|p| {
                        level(p, theme, Scale::Quality, building.quality);
                    });
                    cell(p, widths[2]).with_children(|p| {
                        level(p, theme, Scale::State, building.state);
                    });
                    cell(p, widths[3]).with_child(theme.text(Key::Unknown, theme::MUTED));
                    cell(p, widths[4])
                        .insert(Node {
                            width: px(widths[4]),
                            ..row(4.0)
                        })
                        .with_children(|p| {
                            for i in 0..building.lines.1 {
                                let busy = i < building.lines.0;
                                p.spawn((
                                    Node {
                                        width: px(13),
                                        height: px(13),
                                        border: px(1).all(),
                                        ..default()
                                    },
                                    BorderColor::all(theme::GOOD),
                                    BackgroundColor(if busy { theme::GOOD } else { Color::NONE }),
                                ));
                            }
                        });
                    let people = building.people.to_string();
                    cell(p, widths[5]).with_child(theme.text(people, theme::TEXT));
                    for width in &widths[6..] {
                        cell(p, *width).with_child(theme.text(Key::Unknown, theme::MUTED));
                    }
                });
            }
        });
        note(p, theme, Key::BuildingsSeen);
    }

    fn emblem(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        columns(p).with_children(|p| {
            block(p, 380.0).with_children(|p| {
                p.spawn(theme.text(Key::Name, theme::MUTED));
                let name = self
                    .domain
                    .as_ref()
                    .map_or(Key::NoDomain.into(), |d| d.name.clone());
                p.spawn(theme.title(name, theme::TITLE));
                rule(p);
                p.spawn(theme.text(Key::Motto, theme::MUTED));
                p.spawn(theme.text(Key::Unknown, theme::TEXT));
                rule(p);
                p.spawn(Node {
                    flex_grow: 1.0,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..column(0.0)
                })
                .with_children(|p| {
                    let image = self.domain.as_ref().and_then(|d| d.emblem.clone());
                    coat(p, theme, &image, 230.0);
                });
            });
            main(p).with_children(|p| {
                block(p, 0.0).with_children(|p| note(p, theme, Key::EmblemLater));
            });
        });
    }
}

/// When the craftsmen repair by themselves.
fn upkeep(p: &mut ChildSpawnerCommands, theme: &Theme, rule: UpkeepRule) {
    heading(p, theme, "marteau", Key::Upkeep);
    note(p, theme, Key::UpkeepAlone);
    for (what, now, choices, ask) in [
        (
            Key::RepairObjects,
            rule.objects,
            REPAIR_BELOW,
            (|rule, objects| UpkeepRule { objects, ..rule }) as fn(UpkeepRule, f32) -> _,
        ),
        (Key::RepairBuildings, rule.buildings, UPKEEP_BELOW, |rule, buildings| UpkeepRule {
            buildings,
            ..rule
        }),
    ] {
        p.spawn(theme.text(what, theme::TEXT));
        p.spawn(row(6.0)).with_children(|p| {
            for below in choices {
                let look = if below == now { ButtonLook::Active } else { ButtonLook::Quiet };
                let (icon, word) = match below {
                    0.0 => (None, Key::Never.into()),
                    _ => (Some("hexagone"), format!("{below:.0}")),
                };
                button(p, theme, look, icon, &word, 0.0).insert(Order::Upkeep(ask(rule, below)));
            }
        });
    }
}

/// The emblem of a domain, or a blank shield.
fn coat(p: &mut ChildSpawnerCommands, theme: &Theme, image: &Option<Handle<Image>>, size: f32) {
    match image {
        Some(image) => {
            p.spawn((
                ImageNode::new(image.clone()),
                Node {
                    width: px(size),
                    height: px(size),
                    ..default()
                },
            ));
        }
        None => {
            p.spawn(theme.icon("blason", size, theme::MUTED));
        }
    }
}

fn money(p: &mut ChildSpawnerCommands, theme: &Theme) {
    columns(p).with_children(|p| {
        main(p).with_children(|p| {
            p.spawn(row(40.0)).with_children(|p| {
                for word in [Key::Treasury, Key::ThisWeek] {
                    p.spawn((
                        column(0.0),
                        children![
                            theme.text(word, theme::MUTED),
                            theme.bold(Key::Unknown, 30.0, theme::TEXT)
                        ],
                    ));
                }
            });
            block(p, 0.0).with_children(|p| {
                p.spawn(theme.title(Key::TwelveWeeks, 21.0));
                note(p, theme, Key::MoneyLater);
            });
        });
        p.spawn(Node {
            width: px(500),
            ..column(8.0)
        })
        .with_children(|p| {
            for (title, items) in [
                (
                    Key::Income,
                    [
                        ("commerce", Key::Sales),
                        ("etal", Key::MarketTax),
                        ("maison", Key::HearthTax),
                        ("route", Key::Tolls),
                    ],
                ),
                (
                    Key::Spending,
                    [
                        ("pers", Key::Wages),
                        ("usure", Key::BuildingsUpkeep),
                        ("pain", Key::FoodBought),
                        ("bouclier", Key::Guard),
                    ],
                ),
            ] {
                block(p, 0.0).with_children(|p| {
                    p.spawn(theme.title(title, 21.0));
                    for (icon, name) in items {
                        fact(p, theme, Some(icon), name, Key::Unknown);
                    }
                });
            }
        });
    });
}

fn offices(p: &mut ChildSpawnerCommands, theme: &Theme) {
    columns(p).with_children(|p| {
        main(p).with_children(|p| {
            scroll_list(p, "offices").with_children(|p| {
                for (icon, name, what) in [
                    ("sceau", Key::Deputy, Key::DeputyDoes),
                    ("blason", Key::Seneschal, Key::SeneschalDoes),
                    ("bouclier", Key::Captain, Key::CaptainDoes),
                    ("pieces", Key::Treasurer, Key::TreasurerDoes),
                    ("coupe", Key::Butler, Key::ButlerDoes),
                    ("clef", Key::Chamberlain, Key::ChamberlainDoes),
                    ("ecole", Key::MasterOfApprentices, Key::MasterDoes),
                    ("cheval", Key::Marshal, Key::MarshalDoes),
                    ("patte", Key::Huntsman, Key::HuntsmanDoes),
                ] {
                    table_row(p).with_children(|p| {
                        cell(p, 390.0).with_children(|p| {
                            p.spawn(theme.icon(icon, 22.0, theme::TEXT));
                            two_lines(p, theme, name, what);
                        });
                        cell(p, 200.0).with_child(theme.text(Key::Unknown, theme::MUTED));
                    });
                }
            });
        });
        block(p, 420.0).with_children(|p| {
            p.spawn(theme.title(Key::Offices, theme::TITLE));
            note(p, theme, Key::OfficesLater);
        });
    });
}

fn power(p: &mut ChildSpawnerCommands, theme: &Theme) {
    columns(p).with_children(|p| {
        main(p).with_children(|p| {
            for (i, (name, what, needs)) in [
                (Key::Knight, Key::LocalLord, Key::OneDomain),
                (Key::Baron, Key::LandLord, Key::TwoDomains),
                (Key::Count, Key::RegionLord, Key::FourDomains),
                (Key::Duke, Key::GreatLord, Key::SevenDomains),
                (Key::King, Key::Sovereign, Key::FifteenDomains),
                (Key::Emperor, Key::Supreme, Key::ManySovereigns),
            ]
            .into_iter()
            .enumerate()
            {
                table_row(p)
                    .insert(Node {
                        height: px(70),
                        border: px(1).bottom(),
                        padding: px(12).horizontal(),
                        ..row(20.0)
                    })
                    .with_children(|p| {
                        p.spawn(theme.bold((i + 1).to_string(), 19.0, theme::MUTED));
                        two_lines(p, theme, name, what);
                        cell(p, 230.0).with_child(theme.text(needs, theme::MUTED));
                    });
            }
        });
        block(p, 440.0).with_children(|p| {
            p.spawn(theme.title(Key::Oaths, theme::TITLE));
            note(p, theme, Key::PowerLater);
        });
    });
}
