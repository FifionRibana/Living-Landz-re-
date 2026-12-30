//! The encyclopedia: categories, entries, and the page of one entry. Its names are unique
//! within a category, so a page is known by its name.

use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy_ui_text_input::TextInputBuffer;
use shared::{BiomeTypeEnum, BuildingTypeEnum, ItemTypeEnum, OrganizationType, ProfessionEnum};

use super::facts::Facts;
use super::frame::*;
use super::person::link;
use super::{Drawn, Go, Group, Kit, Nav, Region, clock, show};
use crate::states::{GameView, Overlay};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const CATEGORIES: [Key; 9] = [
    Key::Matters,
    Key::MatterFamilies,
    Key::Objects,
    Key::Buildings,
    Key::Jobs,
    Key::Skills,
    Key::Organizations,
    Key::World,
    Key::Rankings,
];
pub const MATTERS: usize = 0;
pub const OBJECTS: usize = 2;
pub const BUILDINGS: usize = 3;
pub const JOBS: usize = 4;

#[derive(PartialEq)]
pub struct Book {
    pub category: usize,
    pub counts: [usize; CATEGORIES.len()],
    pub entries: Vec<Entry>,
    pub page: Option<Page>,
    pub searching: bool,
}

/// A name, and a few words under it.
#[derive(PartialEq, Clone)]
pub struct Entry {
    pub name: String,
    pub under: String,
}

#[derive(PartialEq, Default)]
pub struct Page {
    pub name: String,
    pub category: usize,
    pub image: Option<Handle<Image>>,
    pub facts: Vec<(Key, String)>,
    /// A title, then names with where they lead.
    pub links: Vec<(Key, Vec<(String, String, Option<Go>)>)>,
}

/// Where the player types what they look for. It lives apart from the page, which is drawn
/// again at each letter.
#[derive(Component)]
pub(super) struct Search;

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Book>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Encyclopedia && *overlay.get() != Overlay::Events;
    let screen = open.then(|| {
        let category = nav.at(Group::Book);
        let all: [Vec<Entry>; CATEGORIES.len()] = std::array::from_fn(|i| entries(&facts, i));
        let counts = all.each_ref().map(Vec::len);
        let wanted = plain(&nav.search);
        let entries: Vec<_> = if wanted.is_empty() {
            all[category].clone()
        } else {
            let found = all.into_iter().flatten();
            found
                .filter(|entry| plain(&entry.name).contains(&wanted))
                .collect()
        };
        let entry = entries
            .iter()
            .find(|entry| entry.name == nav.entry)
            .or(entries.first());
        Book {
            category,
            counts,
            page: entry.map(|entry| page(&facts, category, &entry.name, wanted.is_empty())),
            entries,
            searching: !wanted.is_empty(),
        }
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

/// Without case nor accents, to look for a word.
fn plain(word: &str) -> String {
    word.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'û' | 'ù' | 'ü' => 'u',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

fn matter(kind: i16) -> bool {
    matches!(
        ItemTypeEnum::from_id(kind),
        Some(ItemTypeEnum::Resource | ItemTypeEnum::Consumable)
    )
}

fn buildings() -> impl Iterator<Item = BuildingTypeEnum> {
    (0..=i16::MAX).filter_map(BuildingTypeEnum::from_id)
}

fn jobs() -> impl Iterator<Item = ProfessionEnum> {
    (1..=16).filter_map(ProfessionEnum::from_id)
}

fn entries(facts: &Facts, category: usize) -> Vec<Entry> {
    let entry = |name: String, under: &str| Entry {
        name,
        under: under.into(),
    };
    let mut entries: Vec<_> = match category {
        MATTERS | OBJECTS => facts
            .game
            .items
            .iter()
            .filter(|item| matter(item.item_type_id) == (category == MATTERS))
            .map(|item| entry(facts.item(item.id), text::item_type(item.item_type_id)))
            .collect(),
        BUILDINGS => buildings()
            .map(|kind| entry(text::building(kind).into(), ""))
            .collect(),
        JOBS => jobs()
            .map(|job| entry(job.to_name_fr().into(), ""))
            .collect(),
        6 => (1..=66)
            .map(OrganizationType::from_id)
            .filter(|kind| *kind != OrganizationType::Unknown)
            .map(|kind| entry(text::organization(kind).into(), ""))
            .collect(),
        7 => text::BIOMES
            .iter()
            .filter(|biome| **biome != BiomeTypeEnum::Undefined)
            .map(|biome| entry(text::biome(*biome).into(), Key::Land.fr()))
            .collect(),
        _ => vec![],
    };
    entries.sort_by_cached_key(|entry| plain(&entry.name));
    entries.dedup_by(|a, b| a.name == b.name);
    entries
}

/// The page called `name`, in `category` or, when searching, wherever it is.
fn page(facts: &Facts, category: usize, name: &str, here: bool) -> Page {
    let category = if here {
        category
    } else {
        let has = |i: &usize| entries(facts, *i).iter().any(|entry| entry.name == name);
        (0..CATEGORIES.len()).find(has).unwrap_or(category)
    };
    let mut page = Page {
        name: name.into(),
        category,
        ..default()
    };
    match category {
        MATTERS | OBJECTS => {
            let Some(item) = facts
                .game
                .items
                .iter()
                .find(|item| facts.item(item.id) == name)
            else {
                return page;
            };
            let yes = |yes: bool| String::from(if yes { Key::Yes } else { Key::No });
            page.facts = vec![
                (Key::Weight, format!("{} kg", item.weight_kg)),
                (Key::BasePrice, item.base_price.to_string()),
                (Key::Spoils, yes(item.is_perishable)),
            ];
            let made = facts
                .game
                .recipes
                .iter()
                .filter(|r| r.result_item_id == item.id);
            let used = facts
                .game
                .recipes
                .iter()
                .filter(|r| r.ingredients.iter().any(|i| i.item_id == item.id));
            page.links = vec![
                (Key::MadeIn, made.map(|r| recipe(facts, r.id)).collect()),
                (Key::UsedFor, used.map(|r| recipe(facts, r.id)).collect()),
            ];
        }
        BUILDINGS => {
            let Some(kind) = buildings().find(|kind| text::building(*kind) == name) else {
                return page;
            };
            page.image = facts.building_image(kind);
            page.facts = vec![(Key::Lines, kind.production_lines().to_string())];
            let costs = facts.game.building_costs(kind.to_id() as i32);
            let recipes = facts.game.recipes_for_building(kind.to_id());
            let cost = |item: i32, n: i32| (facts.item(item), format!("× {n}"), None);
            page.links = vec![
                (
                    Key::Materials,
                    costs.iter().map(|c| cost(c.item_id, c.quantity)).collect(),
                ),
                (
                    Key::MakesThere,
                    recipes.iter().map(|r| recipe(facts, r.id)).collect(),
                ),
                (
                    Key::OnTheMap,
                    facts
                        .world
                        .loaded_buildings()
                        .map(|building| building.base_data.cell)
                        .filter(|cell| facts.building(cell) == Some(kind))
                        .map(|cell| (name.into(), Key::GoThere.into(), Some(Go::Cell(cell))))
                        .collect(),
                ),
            ];
        }
        JOBS => {
            let people = facts
                .people()
                .into_iter()
                .filter(|p| p.job.to_name_fr() == name);
            let mut links = vec![(
                Key::InYourDomain,
                people
                    .map(|p| (p.name.clone(), p.place.clone(), Some(Go::Detail(p.id))))
                    .collect(),
            )];
            if let Some(job) = jobs().find(|job| job.to_name_fr() == name) {
                let next = shared::trainable_professions(&job).into_iter();
                let next = next.map(|job| (job.to_name_fr().into(), "".into(), Some(Go::Job(job))));
                links.push((Key::LeadsTo, next.collect()));
            }
            page.links = links;
        }
        _ => {}
    }
    page.links.retain(|(_, links)| !links.is_empty());
    page
}

fn recipe(facts: &Facts, id: i32) -> (String, String, Option<Go>) {
    let recipe = facts.game.recipes.iter().find(|recipe| recipe.id == id);
    let time = recipe.map_or(String::new(), |r| clock::duration(r.craft_duration_seconds));
    (facts.recipe(id), time, None)
}

/// Keep the search field on its place, above the categories, and read it.
pub(super) fn update_search(
    mut commands: Commands,
    theme: Res<Theme>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    mut nav: ResMut<Nav>,
    mut focus: ResMut<InputFocus>,
    fields: Query<(Entity, &Children), With<Search>>,
    typed: Query<&TextInputBuffer>,
) {
    let open = *view.get() == GameView::Encyclopedia && *overlay.get() != Overlay::Events;
    match fields.single() {
        Ok((field, _)) if !open => {
            commands.entity(field).despawn();
            focus.0 = None;
            if !nav.search.is_empty() {
                nav.search.clear();
            }
        }
        Ok((_, inside)) => {
            let words = typed
                .get(inside[0])
                .map_or(String::new(), |words| words.get_text());
            if nav.search != words {
                nav.search = words;
                nav.entry.clear();
            }
        }
        Err(_) if open => {
            commands.spawn((
                Search,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(28),
                    top: px(86),
                    width: px(204),
                    height: px(theme::TARGET),
                    padding: UiRect::axes(px(11), px(9)),
                    border: px(1).all(),
                    border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
                    ..default()
                },
                BorderColor::all(theme::LINE_STRONG),
                BackgroundColor(theme::QUIET),
                GlobalZIndex(1),
                DespawnOnExit(crate::states::AppState::InGame),
                children![input(&theme, Key::SearchFor.fr())],
            ));
        }
        Err(_) => {}
    }
}

impl Region for Book {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        wide(p, kit).with_children(|p| {
            columns(p).with_children(|p| {
                p.spawn(Node {
                    width: px(204),
                    flex_shrink: 0.0,
                    // Room for the search field.
                    padding: px(theme::TARGET + 10.0).top(),
                    ..column(2.0)
                })
                .with_children(|p| {
                    for (i, name) in CATEGORIES.iter().enumerate() {
                        self.category(p, &theme, i, *name);
                    }
                });
                p.spawn(Node {
                    width: px(240),
                    flex_shrink: 0.0,
                    ..column(0.0)
                })
                .with_children(|p| self.names(p, &theme));
                main(p).with_children(|p| self.page(p, &theme));
            });
        });
    }
}

impl Book {
    fn category(&self, p: &mut ChildSpawnerCommands, theme: &Theme, i: usize, name: Key) {
        let lit = i == self.category && !self.searching;
        let (rest, ink) = if lit {
            (theme::ACTIVE, theme::ON_ACTIVE)
        } else {
            (Color::NONE, theme::TEXT)
        };
        p.spawn((
            Button,
            Go::Tab(Group::Book, i),
            Hover(rest, if lit { rest } else { theme::LINE }),
            BackgroundColor(rest),
            Node {
                height: px(theme::TARGET),
                padding: px(10).horizontal(),
                border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
                ..row(0.0)
            },
        ))
        .with_children(|p| {
            p.spawn(theme.bold(name, 15.0, ink));
            spacer(p);
            let count = match self.counts[i] {
                0 => Key::Unknown.into(),
                n => n.to_string(),
            };
            p.spawn(theme.bold(count, 14.0, if lit { ink } else { theme::MUTED }));
        });
    }

    fn names(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        if self.entries.is_empty() {
            note(
                p,
                theme,
                if self.searching {
                    Key::NothingFound
                } else {
                    Key::CategoryLater
                },
            );
        }
        let shown = self.page.as_ref().map(|page| &page.name);
        scroll_list(p, format!("book {}", self.category)).with_children(|p| {
            for entry in &self.entries {
                line(p, Some(&entry.name) == shown, 46.0)
                    .insert(Go::Entry(entry.name.clone()))
                    .with_children(|p| {
                        if entry.under.is_empty() {
                            p.spawn(theme.bold(entry.name.clone(), 15.0, theme::TEXT));
                        } else {
                            two_lines(p, theme, entry.name.clone(), entry.under.clone());
                        }
                    });
            }
        });
    }

    fn page(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let Some(page) = &self.page else {
            return;
        };
        p.spawn(row(16.0)).with_children(|p| {
            if let Some(image) = &page.image {
                p.spawn((
                    ImageNode::new(image.clone()),
                    Node {
                        width: px(110),
                        ..default()
                    },
                ));
            }
            p.spawn((
                column(0.0),
                children![
                    theme.title(page.name.clone(), 32.0),
                    theme.text(CATEGORIES[page.category], theme::MUTED)
                ],
            ));
        });
        for (what, value) in &page.facts {
            fact(p, theme, None, *what, value.clone());
        }
        scroll_list(p, format!("page {}", page.name)).with_children(|p| {
            for (title, links) in &page.links {
                p.spawn(theme.title(*title, 21.0));
                p.spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    margin: UiRect::axes(px(0), px(8)),
                    row_gap: px(6),
                    flex_shrink: 0.0,
                    ..row(6.0)
                })
                .with_children(|p| {
                    for (name, under, go) in links {
                        let node = Node {
                            width: px(232),
                            min_height: px(48),
                            justify_content: JustifyContent::Center,
                            padding: UiRect::axes(px(10), px(5)),
                            ..column(0.0)
                        };
                        well(p, node).with_children(|p| {
                            let words = theme.bold(name.clone(), 15.0, theme::TEXT);
                            match go {
                                Some(go) => link(p, words, go.clone()),
                                None => {
                                    p.spawn(words);
                                }
                            }
                            if !under.is_empty() {
                                p.spawn(theme.text(under.clone(), theme::MUTED));
                            }
                        });
                    }
                });
            }
            note(p, theme, Key::PageLater);
        });
    }
}
