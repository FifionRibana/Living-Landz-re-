//! The people: one in detail, all in a list, what they need, their families, their training.

use bevy::prelude::*;
use shared::{EquipmentSlotEnum, ProfessionEnum, trainable_professions};

use super::facts::{Facts, Person};
use super::frame::*;
use super::orders::Order;
use super::person::{link, task, wheel};
use super::sheet::time_left;
use super::todo::{face, state};
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::resources::UnitSelectionState;
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const TABS: [(&str, Key); 5] = [
    ("pers", Key::Detail),
    ("liste", Key::List),
    ("assiette", Key::Needs),
    ("arbreg", Key::Families),
    ("ecole", Key::Training),
];

/// Titles and widths of the list. The last ones wait for the server.
const COLUMNS: [(Key, f32); 9] = [
    (Key::Name, 228.0),
    (Key::Trade_, 133.0),
    (Key::Work, 216.0),
    (Key::Place, 200.0),
    (Key::BestAt, 145.0),
    (Key::Health, 73.0),
    (Key::Energy, 72.0),
    (Key::StressLevel, 60.0),
    (Key::Tools, 60.0),
];

#[derive(PartialEq)]
pub struct People {
    pub tab: usize,
    pub detail: usize,
    pub free_only: bool,
    pub sort: usize,
    pub trade: usize,
    pub people: Vec<Person>,
    /// Index of the one shown.
    pub chosen: usize,
    /// What they wear, by place, then what they carry.
    pub worn: Vec<(EquipmentSlotEnum, Option<(String, f32)>)>,
    pub carried: Vec<(String, i32)>,
    pub weight: f32,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<People>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    chosen: Res<UnitSelectionState>,
) {
    let open = *view.get() == GameView::People && *overlay.get() != Overlay::Events;
    let screen = open.then(|| {
        let mut people = facts.people();
        let sort = nav.at(Group::Sort);
        people.sort_by_cached_key(|person| match sort {
            1 => person.job_name().to_owned(),
            2 => person
                .task
                .as_ref()
                .map_or(String::new(), |task| task.name.clone()),
            3 => person.place.clone(),
            _ => {
                if person.lord {
                    String::new()
                } else {
                    person.name.clone()
                }
            }
        });
        let shown = people
            .iter()
            .position(|p| Some(p.id) == chosen.primary())
            .unwrap_or(0);
        let items = people
            .get(shown)
            .and_then(|person| facts.stock.get_inventory(person.id))
            .map_or(&[][..], |items| items);
        use EquipmentSlotEnum::*;
        let worn = [
            MainHand, OffHand, Head, Chest, Hands, Legs, Feet, Back, Neck,
        ];
        People {
            tab: nav.at(Group::People),
            detail: nav.at(Group::Detail),
            free_only: nav.at(Group::Filter) == 1,
            sort,
            trade: nav.at(Group::Trade),
            chosen: shown,
            worn: worn
                .map(|place| {
                    let item = items
                        .iter()
                        .find(|item| item.is_equipped && item.equipment_slot == Some(place));
                    (place, item.map(|i| (facts.item(i.item_id), i.quality)))
                })
                .to_vec(),
            carried: items
                .iter()
                .filter(|item| !item.is_equipped)
                .map(|item| (facts.item(item.item_id), item.quantity))
                .collect(),
            weight: items
                .iter()
                .map(|i| i.weight_kg * i.quantity as f32)
                .fold(0.0, |sum, weight| sum + weight),
            people,
        }
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

impl Region for People {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let tabs_of = |p: &mut ChildSpawnerCommands| {
            let items = TABS.map(|(icon, key)| (icon, key.fr()));
            tabs(p, &theme, &items, self.tab, |i| Go::Tab(Group::People, i));
        };
        wide(p, kit).with_children(|p| match self.tab {
            0 => {
                columns(p).with_children(|p| {
                    p.spawn(Node {
                        width: px(300),
                        flex_shrink: 0.0,
                        ..column(8.0)
                    })
                    .with_children(|p| {
                        tabs_of(p);
                        self.names(p, kit, &theme);
                    });
                    main(p)
                        .insert(Node {
                            flex_grow: 1.0,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..column(12.0)
                        })
                        .with_children(|p| {
                            wheel(p, 480.0);
                            note(p, &theme, Key::SkillsLater);
                        });
                    block(p, 360.0).with_children(|p| self.detail(p, &theme));
                });
            }
            1 => self.list(p, kit, &theme, tabs_of),
            2 => {
                columns(p).with_children(|p| {
                    main(p).with_children(|p| {
                        tabs_of(p);
                        needs(p, &theme);
                    });
                    block(p, 360.0).with_children(|p| {
                        p.spawn(theme.title(Key::WhoLacksWhat, 23.0));
                        note(p, &theme, Key::LacksLater);
                    });
                });
            }
            3 => {
                columns(p).with_children(|p| {
                    main(p).with_children(|p| {
                        tabs_of(p);
                        note(p, &theme, Key::FamiliesLater);
                    });
                    block(p, 360.0).with_children(|p| {
                        self.who(p, kit, &theme);
                        self.gifts(p, &theme);
                    });
                });
            }
            _ => {
                tabs_of(p);
                self.training(p, kit, &theme);
            }
        });
    }
}

impl People {
    /// The people on the left, to choose whose detail is shown.
    fn names(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        scroll_list(p, "names").with_children(|p| {
            for (i, person) in self.people.iter().enumerate() {
                line(p, i == self.chosen, 60.0)
                    .insert(Go::Person(person.id))
                    .with_children(|p| {
                        face(p, kit, person);
                        two_lines(p, theme, person.first_name.clone(), person.job_name());
                    });
            }
        });
    }

    fn who(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(person) = self.people.get(self.chosen) else {
            note(p, theme, Key::Nobody);
            return;
        };
        p.spawn(row(12.0)).with_children(|p| {
            face(p, kit, person);
            p.spawn((
                column(-2.0),
                children![
                    theme.title(person.first_name.clone(), theme::TITLE),
                    theme.text(person.job_name(), theme::MUTED)
                ],
            ));
        });
    }

    /// Their gifts, which the server does not send yet.
    fn gifts(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        for (icon, gift) in [
            ("marteau", Key::Vigour),
            ("main", Key::Skill),
            ("oeil", Key::Perception),
            ("ecole", Key::Mind),
            ("bouclier", Key::Will),
            ("pers", Key::Presence),
        ] {
            fact(p, theme, Some(icon), gift, Key::Unknown);
        }
        note(p, theme, Key::GiftsLater);
    }

    fn detail(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let Some(person) = self.people.get(self.chosen) else {
            note(p, theme, Key::Nobody);
            return;
        };
        p.spawn(row(12.0)).with_children(|p| {
            p.spawn(theme.title(person.name.clone(), theme::TITLE));
        });
        let job = theme.text(person.job_name(), theme::MUTED);
        link(p, job, Go::Job(person.job));
        if person.lord {
            note(p, theme, Key::ItIsYou);
        }
        let words = [
            Key::Skills.fr(),
            Key::StateAndLife.fr(),
            Key::Equipment.fr(),
        ];
        segmented(p, theme, &words, self.detail, |i| Go::Tab(Group::Detail, i));
        match self.detail {
            0 => {
                fact(
                    p,
                    theme,
                    Some("etoile"),
                    Key::Level,
                    person.level.to_string(),
                );
                self.gifts(p, theme);
            }
            1 => {
                task(p, theme, person);
                for (icon, name) in [
                    ("energie", Key::Energy),
                    ("stress", Key::StressLevel),
                    ("sante", Key::Health),
                ] {
                    fact(p, theme, Some(icon), name, Key::Unknown);
                }
                fact(p, theme, Some("place"), Key::Place, person.place.clone());
                fact(
                    p,
                    theme,
                    Some("pieces"),
                    Key::Purse,
                    text::number(person.coins),
                );
                for name in [Key::Age, Key::LivesAt, Key::Mood_] {
                    fact(p, theme, None, name, Key::Unknown);
                }
            }
            _ => {
                scroll_list(p, "equipment").with_children(|p| {
                    for (place, item) in &self.worn {
                        p.spawn(Node {
                            height: px(40),
                            flex_shrink: 0.0,
                            ..row(10.0)
                        })
                        .with_children(|p| {
                            let word = text::worn_at(*place);
                            match item {
                                Some((name, quality)) => {
                                    p.spawn(theme.bold(name.clone(), 15.0, theme::TEXT));
                                    spacer(p);
                                    level(p, theme, Scale::Quality, quality * 5.0);
                                }
                                None => {
                                    p.spawn(theme.icon("plus", 14.0, theme::MUTED));
                                    p.spawn(theme.text(word, theme::MUTED));
                                }
                            }
                        });
                    }
                    let weight = format!("{:.1} kg", self.weight);
                    fact(p, theme, Some("poids"), Key::Carries, weight);
                    for (name, quantity) in &self.carried {
                        fact(p, theme, None, name.clone(), text::number(*quantity));
                    }
                });
            }
        }
    }

    fn list(
        &self,
        p: &mut ChildSpawnerCommands,
        kit: &mut Kit,
        theme: &Theme,
        tabs_of: impl Fn(&mut ChildSpawnerCommands),
    ) {
        let free = self
            .people
            .iter()
            .filter(|person| person.task.is_none())
            .count();
        p.spawn(row(6.0)).with_children(|p| {
            tabs_of(p);
            spacer(p);
            for (i, icon, tip, count) in [
                (0, "tous", Key::Everyone, self.people.len()),
                (1, "ok", Key::FreeOnes, free),
            ] {
                let look = if (i == 1) == self.free_only {
                    ButtonLook::Active
                } else {
                    ButtonLook::Quiet
                };
                button(p, theme, look, Some(icon), &count.to_string(), 0.0)
                    .insert((Go::Tab(Group::Filter, i), Tooltip(tip.into())));
            }
        });
        p.spawn(column(0.0)).with_children(|p| {
            let titles = COLUMNS.map(|(key, width)| (key.fr(), width));
            table_header(p, theme, &titles, self.sort, |i| Go::Tab(Group::Sort, i));
        });
        scroll_list(p, "people").with_children(|p| {
            let shown = self
                .people
                .iter()
                .filter(|p| !self.free_only || p.task.is_none());
            for person in shown {
                table_row(p).with_children(|p| {
                    let widths = COLUMNS.map(|column| column.1);
                    cell(p, widths[0]).with_children(|p| {
                        face(p, kit, person);
                        let name = theme.bold(person.name.clone(), 15.0, theme::TEXT);
                        link(p, name, Go::Detail(person.id));
                    });
                    cell(p, widths[1]).with_children(|p| {
                        let name = theme.text(person.job_name(), theme::TEXT);
                        link(p, name, Go::Job(person.job));
                    });
                    cell(p, widths[2]).with_children(|p| match &person.task {
                        Some(task) => {
                            p.spawn(column(-2.0)).with_children(|p| {
                                p.spawn(theme.text(task.name.clone(), theme::TEXT));
                                time_left(p, theme, &task.end);
                            });
                        }
                        None => state(p, theme, person),
                    });
                    cell(p, widths[3]).with_children(|p| {
                        let place = theme.text(person.place.clone(), theme::TEXT);
                        link(p, place, Go::Cell(person.cell));
                    });
                    for width in &widths[4..] {
                        cell(p, *width).with_child(theme.text(Key::Unknown, theme::MUTED));
                    }
                });
            }
        });
    }

    /// Every trade; those the person can learn now come first.
    fn training(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(person) = self.people.get(self.chosen) else {
            note(p, theme, Key::Nobody);
            return;
        };
        // Their own trade first: they can go on practising it.
        let own = (person.job != ProfessionEnum::Unknown).then_some(person.job);
        let mut open: Vec<_> = own.into_iter().collect();
        open.extend(trainable_professions(&person.job));
        let others = (1..=18).filter_map(ProfessionEnum::from_id);
        let trades: Vec<_> = open
            .iter()
            .copied()
            .chain(others.filter(|trade| !open.contains(trade)))
            .collect();
        let shown = self.trade.min(trades.len() - 1);
        columns(p).with_children(|p| {
            block(p, 262.0).with_children(|p| {
                self.who(p, kit, theme);
                self.gifts(p, theme);
            });
            main(p)
                .insert(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    flex_wrap: FlexWrap::Wrap,
                    align_content: AlignContent::Start,
                    column_gap: px(6),
                    row_gap: px(6),
                    ..default()
                })
                .with_children(|p| {
                    for (i, trade) in trades.iter().enumerate() {
                        let ink = if i < open.len() {
                            theme::TEXT
                        } else {
                            theme::MUTED
                        };
                        let edge = if i == shown {
                            theme::ACTIVE
                        } else {
                            Color::NONE
                        };
                        p.spawn((
                            Button,
                            Go::Tab(Group::Trade, i),
                            Hover(theme::WELL, theme::LINE),
                            BackgroundColor(theme::WELL),
                            BorderColor::all(edge),
                            Node {
                                width: px(130),
                                height: px(100),
                                border: px(2).all(),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                ..column(8.0)
                            },
                            children![
                                theme.icon(text::job_icon(*trade), 30.0, ink),
                                theme.bold(trade.to_name_fr(), 15.0, ink)
                            ],
                        ));
                    }
                });
            block(p, 330.0).with_children(|p| {
                let trade = trades[shown];
                p.spawn(row(12.0)).with_children(|p| {
                    p.spawn(theme.icon(text::job_icon(trade), 30.0, theme::TEXT));
                    p.spawn(theme.title(trade.to_name_fr(), theme::TITLE));
                });
                note(p, theme, Key::TrainingLater);
                spacer(p);
                if shown >= open.len() {
                    let from = Key::CannotLearn.with(person.job.to_name_fr().to_lowercase());
                    p.spawn(theme.text(from, theme::MUTED));
                } else if person.task.as_ref().is_some_and(|task| task.work.is_none()) {
                    note(p, theme, Key::Busy);
                } else {
                    p.spawn(row(0.0)).with_children(|p| {
                        button(p, theme, ButtonLook::Main, None, Key::Start.fr(), 1.0)
                            .insert(Order::Train(trade));
                    });
                }
            });
        });
    }
}

/// What the domain needs each day: the rows are known, the numbers are not.
fn needs(p: &mut ChildSpawnerCommands, theme: &Theme) {
    let columns = [
        (Key::ToLive, 185.0),
        (Key::EatenDaily, 218.0),
        (Key::InAll, 145.0),
        (Key::LastsFor, 72.0),
        (Key::Satisfaction, 113.0),
        (Key::Happiness, 70.0),
    ];
    p.spawn(Node {
        height: px(theme::TARGET),
        ..row(0.0)
    })
    .with_children(|p| {
        for (title, width) in columns {
            cell(p, width).with_child(theme.text(title, theme::MUTED));
        }
    });
    for (icon, need) in [
        ("assiette", Key::ToEat),
        ("biere", Key::ToDrink),
        ("etoffe", Key::ToDress),
        ("maison", Key::ToHouse),
        ("flamme", Key::ToWarm),
        ("sante", Key::ToHeal),
        ("masque", Key::ToEnjoy),
        ("priere", Key::ToPray),
    ] {
        table_row(p)
            .insert(Node {
                height: px(50),
                border: px(1).bottom(),
                ..row(0.0)
            })
            .with_children(|p| {
                cell(p, columns[0].1).with_children(|p| {
                    p.spawn(theme.icon(icon, 20.0, theme::TEXT));
                    p.spawn(theme.bold(need, 15.0, theme::TEXT));
                });
                for (_, width) in &columns[1..] {
                    cell(p, *width).with_child(theme.text(Key::Unknown, theme::MUTED));
                }
            });
    }
    note(p, theme, Key::NeedsLater);
}
