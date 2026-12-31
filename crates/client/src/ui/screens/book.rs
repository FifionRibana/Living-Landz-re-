//! The encyclopedia: categories, entries, and the page of one entry. What a page says is in
//! `pages`.

use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy_ui_text_input::TextInputBuffer;

use super::facts::Facts;
use super::frame::*;
use super::pages::{CATEGORIES, Page, Subject, Tile, page, subjects};
use super::person::link;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::state::resources::GameDataCache;
use crate::states::{GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

#[derive(PartialEq)]
pub struct Book {
    pub category: usize,
    pub counts: [usize; CATEGORIES.len()],
    pub entries: Vec<Entry>,
    pub page: Option<Page>,
    pub image: Option<Handle<Image>>,
    pub searching: bool,
}

/// A name, and a few words under it.
#[derive(PartialEq, Clone)]
pub struct Entry {
    pub subject: Subject,
    pub category: usize,
    pub name: String,
    pub under: String,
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
    mut index: Local<Vec<Entry>>,
) {
    let open = *view.get() == GameView::Encyclopedia && *overlay.get() != Overlay::Events;
    if facts.game.is_changed() || index.is_empty() {
        *index = entries(&facts.game);
    }
    let screen = open.then(|| {
        let mut counts = [0; CATEGORIES.len()];
        index.iter().for_each(|entry| counts[entry.category] += 1);
        let category = nav.at(Group::Book);
        let wanted = plain(&nav.search);
        let entries: Vec<Entry> = index
            .iter()
            .filter(|entry| match wanted.as_str() {
                "" => entry.category == category,
                _ => plain(&entry.name).contains(&wanted),
            })
            .cloned()
            .collect();
        let shown = entries
            .iter()
            .find(|entry| Some(entry.subject) == nav.entry)
            .or(entries.first())
            .map(|entry| entry.subject);
        Book {
            category,
            counts,
            page: shown.map(|subject| page(&facts.game, &facts.home(), subject)),
            image: match shown {
                Some(Subject::Building(kind)) => facts.building_image(kind),
                _ => None,
            },
            entries,
            searching: !wanted.is_empty(),
        }
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

/// Everything that has a page, by name.
pub fn entries(game: &GameDataCache) -> Vec<Entry> {
    let mut entries: Vec<Entry> = subjects(game)
        .into_iter()
        .map(|subject| Entry {
            subject,
            category: subject.category(game),
            name: subject.name(game),
            under: subject.under(game),
        })
        .collect();
    entries.sort_by_cached_key(|entry| plain(&entry.name));
    entries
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
        .collect::<String>()
        .replace('œ', "oe")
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
    mut last: Local<String>,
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
        Ok((field, inside)) => {
            let words = typed
                .get(inside[0])
                .map_or(String::new(), |words| words.get_text());
            if *last != words {
                nav.search = words.clone();
                nav.entry = None;
                *last = words;
            } else if nav.search != words {
                // A page was opened: what was looked for is forgotten.
                commands.entity(field).despawn();
                focus.0 = None;
            }
        }
        Err(_) if open => {
            last.clear();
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
                        if self.counts[i] > 0 {
                            self.category(p, &theme, i, *name);
                        }
                    }
                });
                p.spawn(Node {
                    width: px(240),
                    flex_shrink: 0.0,
                    ..column(0.0)
                })
                .with_children(|p| self.names(p, &theme));
                main(p).with_children(|p| self.page(p, kit, &theme));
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
            let count = self.counts[i].to_string();
            p.spawn(theme.bold(count, 14.0, if lit { ink } else { theme::MUTED }));
        });
    }

    fn names(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        if self.entries.is_empty() {
            note(p, theme, Key::NothingFound);
        }
        let shown = self.page.as_ref().map(|page| page.subject);
        const LINE: f32 = 48.0;
        let mut entries = self.entries.iter();
        let at = entries.position(|entry| Some(entry.subject) == shown);
        let mut list = scroll_list(p, format!("book {}", self.category));
        list.insert(Reveal(at.unwrap_or(0) as f32 * LINE, LINE));
        list.with_children(|p| {
            for entry in &self.entries {
                line(p, Some(entry.subject) == shown, LINE)
                    .insert(Go::Entry(entry.subject))
                    .with_children(|p| {
                        two_lines(p, theme, entry.name.clone(), entry.under.clone());
                    });
            }
        });
    }

    fn page(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(page) = &self.page else {
            return;
        };
        let name = format!("page {:?}", page.subject);
        let mut whole = scroll_list(p, name);
        whole.with_children(|p| {
            p.spawn(Node {
                flex_shrink: 0.0,
                padding: px(12).bottom(),
                ..row(18.0)
            })
            .with_children(|p| {
                if let Some(pieces) = &page.wheel {
                    let words = None::<fn(usize) -> Go>;
                    wheel(p, &mut kit.wheels, theme, pieces, 118.0, words);
                } else if let Some(image) = &self.image {
                    p.spawn((
                        ImageNode::new(image.clone()),
                        Node {
                            width: px(118),
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                }
                p.spawn(Node {
                    flex_shrink: 1.0,
                    ..column(3.0)
                })
                .with_children(|p| {
                    p.spawn(theme.title(page.name.clone(), 32.0));
                    p.spawn(theme.text(page.kind.clone(), theme::MUTED));
                    if let Some(sentence) = &page.sentence {
                        p.spawn(theme.text(sentence.clone(), theme::TEXT));
                    }
                });
            });
            p.spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                flex_shrink: 0.0,
                row_gap: px(10),
                align_items: AlignItems::Start,
                padding: px(8).bottom(),
                ..row(30.0)
            })
            .with_children(|p| {
                for (title, value, to) in &page.facts {
                    p.spawn(column(0.0)).with_children(|p| {
                        p.spawn(theme.text(title.clone(), theme::MUTED));
                        let value = theme.bold(value.clone(), 15.0, theme::TEXT);
                        match to {
                            Some(to) => link(p, value, Go::Read(*to)),
                            None => {
                                p.spawn(value);
                            }
                        }
                    });
                }
            });
            if page.sentence.is_none() && page.facts.is_empty() && page.blocks.is_empty() {
                note(p, theme, Key::NothingYet);
            }
            for block in &page.blocks {
                p.spawn((
                    Node {
                        padding: px(6).top(),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    children![theme.title(block.title.clone(), 21.0)],
                ));
                p.spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    margin: px(6).vertical(),
                    row_gap: px(6),
                    flex_shrink: 0.0,
                    align_items: AlignItems::Stretch,
                    ..row(6.0)
                })
                .with_children(|p| {
                    for tile in &block.tiles {
                        draw_tile(p, kit, theme, tile);
                    }
                });
            }
        });
    }
}

fn draw_tile(p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, tile: &Tile) {
    let node = Node {
        width: px(238),
        min_height: px(50),
        padding: UiRect::axes(px(8), px(4)),
        ..row(9.0)
    };
    well(p, node).with_children(|p| {
        if let Some(face) = &tile.face {
            let face = Token {
                image: Some(face.clone()),
                ..default()
            };
            token(p, &mut kit.tokens, face, vec2(35.0, 40.0));
        }
        if tile.lacks {
            p.spawn(theme.icon("alerte", 15.0, theme::BAD));
        }
        p.spawn(Node {
            flex_shrink: 1.0,
            ..column(0.0)
        })
        .with_children(|p| {
            let words = theme.bold(tile.name.clone(), 15.0, theme::TEXT);
            match &tile.go {
                Some(go) => link(p, words, go.clone()),
                None => {
                    p.spawn(words);
                }
            }
            if !tile.under.is_empty() {
                p.spawn(theme.text(tile.under.clone(), theme::MUTED));
            }
        });
    });
}
