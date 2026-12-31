use bevy::prelude::*;
use shared::atlas::MoonAtlas;

use super::clock::Now;
use super::facts::Facts;
use super::{Drawn, Go, Kit, Nav, Region, at, show};
use crate::state::resources::{GameTimeConfig, NotificationState};
use crate::states::{GameView, Overlay};
use crate::ui::fabric::THREAD;
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

const HEIGHT: f32 = 58.0;
/// Height of the two pieces of the reduced header.
const REDUCED: f32 = 46.0;

#[derive(PartialEq, Clone)]
pub struct Header {
    pub name: String,
    pub emblem: Option<Handle<Image>>,
    /// The screen shown, if it is one of the seven or the settings.
    pub screen: Option<GameView>,
    pub side: Overlay,
    pub reduced: bool,
    pub values: bool,
    pub food: String,
    pub coins: String,
    pub temperature: String,
    pub now: Now,
    pub moon: Option<Handle<Image>>,
    pub letters: usize,
    pub events: usize,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Header>)>,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    facts: Facts,
    time: Res<GameTimeConfig>,
    moons: Res<MoonAtlas>,
    news: Res<NotificationState>,
) {
    let now = Now::get(&time);
    let domain = facts.player.organization.as_ref();
    let header = Header {
        name: domain.map_or(Key::NoDomain.into(), |d| d.name.clone()),
        emblem: domain
            .and_then(|d| d.emblem_url.as_deref())
            .map(|path| kit.theme.image(path)),
        // The scene inside a cell stands for the map.
        screen: match (overlay.get(), view.get()) {
            (Overlay::Events, _) => None,
            (_, GameView::Cell) => Some(GameView::Map),
            (_, view) => Some(*view),
        },
        side: *overlay.get(),
        reduced: nav.reduced,
        values: nav.values,
        food: facts.reserves().unwrap_or(Key::Unknown.into()),
        coins: Key::Unknown.into(),
        temperature: Key::Unknown.into(),
        now,
        moon: moons.get_handle(now.moon).cloned(),
        letters: 0,
        events: news.unread,
    };
    show(&mut commands, &mut kit, &drawn, Some(header));
}

pub fn icon_of(view: GameView) -> (&'static str, Key) {
    match view {
        GameView::Map | GameView::Cell => ("carte", Key::Map),
        GameView::People => ("gens", Key::People),
        GameView::Domain => ("tour", Key::Domain),
        GameView::Production => ("production", Key::Production),
        GameView::Market => ("commerce", Key::Market),
        GameView::Encyclopedia => ("livre", Key::Encyclopedia),
        GameView::Messages => ("message", Key::Messages),
        GameView::Settings => ("roue", Key::Settings),
    }
}

impl Region for Header {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        if self.reduced {
            let piece = Node {
                height: px(REDUCED),
                padding: px(8).horizontal(),
                border_radius: BorderRadius::all(px(theme::RADIUS)),
                ..row(0.0)
            };
            cloth(p, &kit.fabrics.plain, at(12.0, 10.0, piece.clone())).with_children(|p| {
                self.name(p, kit, 21.0);
                self.screens(p, kit);
                self.reduce(p, kit);
            });
            // The thread of the domain stands on the left of the first piece.
            p.spawn((
                at(
                    12.0,
                    10.0,
                    Node {
                        width: px(5),
                        height: px(REDUCED),
                        border_radius: BorderRadius::left(px(theme::RADIUS)),
                        ..default()
                    },
                ),
                BackgroundColor(kit.theme.domain),
            ));
            let right = Node {
                position_type: PositionType::Absolute,
                right: px(12),
                top: px(10),
                ..piece
            };
            cloth(p, &kit.fabrics.plain, right).with_children(|p| self.signs(p, kit));
        } else {
            let whole = Node {
                width: percent(100),
                height: px(HEIGHT + THREAD),
                padding: UiRect {
                    left: px(12),
                    right: px(8),
                    bottom: px(THREAD),
                    ..default()
                },
                ..row(0.0)
            };
            cloth(p, &kit.fabrics.header, whole).with_children(|p| {
                self.name(p, kit, 23.0);
                self.screens(p, kit);
                p.spawn(Node {
                    flex_grow: 1.0,
                    ..default()
                });
                self.signs(p, kit);
                self.reduce(p, kit);
            });
        }
    }
}

impl Header {
    fn height(&self) -> f32 {
        if self.reduced { REDUCED } else { HEIGHT }
    }

    fn name(&self, p: &mut ChildSpawnerCommands, kit: &Kit, size: f32) {
        let theme = &kit.theme;
        p.spawn((
            Button,
            Go::Screen(GameView::Domain),
            Tooltip(Key::Domain.into()),
            Node {
                height: px(self.height()),
                min_width: px(if self.reduced { 218 } else { 261 }),
                padding: px(4).left(),
                ..row(if self.reduced { 9.0 } else { 11.0 })
            },
        ))
        .with_children(|p| {
            let side = if self.reduced { 28.0 } else { 34.0 };
            match &self.emblem {
                Some(image) => {
                    p.spawn((
                        ImageNode::new(image.clone()),
                        Node {
                            width: px(side),
                            height: px(side),
                            ..default()
                        },
                    ));
                }
                None => {
                    p.spawn(theme.icon("blason", side, theme::MUTED));
                }
            }
            p.spawn((
                theme.title(self.name.clone(), size),
                TextLayout::new_with_no_wrap(),
            ));
            p.spawn(theme.icon("tri", 10.0, theme::TEXT));
        });
    }

    /// A square the height of the header, with its icon in the middle.
    fn button<'a>(
        &self,
        p: &'a mut ChildSpawnerCommands,
        kit: &Kit,
        icon: &str,
        tip: Key,
        go: Go,
        lit: bool,
    ) -> EntityCommands<'a> {
        let theme = &kit.theme;
        let rest = if lit { theme::LINE } else { Color::NONE };
        let mut button = p.spawn((
            Button,
            Hover(rest, theme::LINE),
            BackgroundColor(rest),
            Tooltip(tip.into()),
            go,
            Node {
                min_width: px(theme::TARGET),
                height: px(self.height()),
                justify_content: JustifyContent::Center,
                ..row(0.0)
            },
        ));
        button.with_child(theme.icon(icon, 23.0, theme::TEXT));
        button
    }

    fn screens(&self, p: &mut ChildSpawnerCommands, kit: &Kit) {
        let theme = &kit.theme;
        for view in GameView::SCREENS {
            let active = self.screen == Some(view);
            // Reduced, the map has its place only when it is not already there.
            if self.reduced && active && view == GameView::Map {
                continue;
            }
            let (icon, word) = icon_of(view);
            let counted = view == GameView::Messages && self.letters > 0;
            // A word or a count beside the icon.
            let wide = !self.reduced && (active || counted);
            let mut button = p.spawn((
                Button,
                Hover(Color::NONE, theme::LINE),
                Tooltip(word.into()),
                Go::Screen(view),
                BackgroundColor(Color::NONE),
                Node {
                    height: px(self.height()),
                    min_width: px(if self.reduced { 44 } else { 50 }),
                    padding: px(if wide { 12 } else { 0 }).horizontal(),
                    justify_content: JustifyContent::Center,
                    ..row(10.0)
                },
            ));
            button.with_children(|p| {
                let ink = if active || self.reduced {
                    theme::TEXT
                } else {
                    theme::MUTED
                };
                p.spawn(theme.icon(icon, if self.reduced { 23.0 } else { 25.0 }, ink));
                if active && !self.reduced {
                    p.spawn(theme.bold(word, theme::BODY, theme::TEXT));
                }
                if active {
                    p.spawn((
                        Node {
                            width: percent(100),
                            height: px(4),
                            ..at(0.0, 0.0, default())
                        },
                        BackgroundColor(theme.domain),
                    ));
                }
                if counted {
                    count(p, kit, self.letters, self.reduced);
                }
            });
        }
    }

    /// What the player keeps an eye on, then the buttons of the right.
    fn signs(&self, p: &mut ChildSpawnerCommands, kit: &Kit) {
        let theme = &kit.theme;
        for (icon, value, tip) in [
            ("pain", &self.food, Key::FoodDays),
            ("pieces", &self.coins, Key::Coins),
            ("temp", &self.temperature, Key::Temperature),
        ] {
            p.spawn((
                Interaction::default(),
                Tooltip(tip.into()),
                Node {
                    height: px(self.height()),
                    padding: px(8).horizontal(),
                    ..row(6.0)
                },
            ))
            .with_children(|p| {
                p.spawn(theme.icon(icon, 17.0, theme::TEXT));
                p.spawn(theme.bold(value.clone(), theme::BODY, theme::TEXT));
            });
        }
        let lit = self.side == Overlay::Time;
        let rest = if lit { theme::LINE } else { Color::NONE };
        p.spawn((
            Button,
            Hover(rest, theme::LINE),
            BackgroundColor(rest),
            Tooltip(Key::SeasonAndHour.into()),
            Go::Side(Overlay::Time),
            Node {
                height: px(self.height()),
                padding: px(10).horizontal(),
                margin: px(4).horizontal(),
                ..row(9.0)
            },
        ))
        .with_children(|p| {
            let light = if self.now.is_day() { "soleil" } else { "nuit" };
            p.spawn(theme.icon(self.now.season.icon(), 17.0, theme::TEXT));
            p.spawn(theme.icon(light, 17.0, theme::TEXT));
            p.spawn(theme.bold(format!("{} h", self.now.hour), theme::BODY, theme::TEXT));
            if let Some(moon) = &self.moon {
                p.spawn((
                    ImageNode::new(moon.clone()),
                    Node {
                        width: px(32),
                        height: px(32),
                        margin: px(8).left(),
                        ..default()
                    },
                ));
            }
        });
        self.button(
            p,
            kit,
            "cloche",
            Key::Events,
            Go::Side(Overlay::Events),
            self.side == Overlay::Events,
        )
        .with_children(|p| {
            if self.events > 0 {
                count(p, kit, self.events, true);
            }
        });
        self.button(p, kit, "oeil", Key::ShowValues, Go::Values, self.values);
        if !self.reduced {
            let settings = Go::Screen(GameView::Settings);
            let lit = self.screen == Some(GameView::Settings);
            self.button(p, kit, "roue", Key::Settings, settings, lit);
        }
    }

    fn reduce(&self, p: &mut ChildSpawnerCommands, kit: &Kit) {
        let (icon, tip) = if self.reduced {
            ("agrandir", Key::ExpandHeader)
        } else {
            ("reduire", Key::ReduceHeader)
        };
        self.button(p, kit, icon, tip, Go::Reduce, false);
    }
}

/// A piece of cloth in a row, which stops clicks.
fn cloth<'a>(
    p: &'a mut ChildSpawnerCommands,
    fabric: &Handle<crate::ui::fabric::FabricMaterial>,
    node: Node,
) -> EntityCommands<'a> {
    p.spawn((
        MaterialNode(fabric.clone()),
        node,
        BoxShadow::new(theme::SHADOW, px(0), px(3), px(0), px(5)),
        Interaction::default(),
        bevy::ui::FocusPolicy::Block,
        Pickable::default(),
    ))
}

/// A round golden count, at the top right of its button or beside its icon.
fn count(p: &mut ChildSpawnerCommands, kit: &Kit, n: usize, corner: bool) {
    let (place, side) = if corner {
        (PositionType::Absolute, 0)
    } else {
        (PositionType::Relative, -5)
    };
    p.spawn((
        Node {
            position_type: place,
            right: if corner { px(1) } else { auto() },
            top: if corner { px(8) } else { auto() },
            margin: px(side).left(),
            min_width: px(18),
            height: px(18),
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::MAX,
            ..row(0.0)
        },
        BackgroundColor(theme::ACCENT),
        children![
            kit.theme
                .bold(n.to_string(), theme::SMALL, theme::ON_ACCENT)
        ],
    ));
}
