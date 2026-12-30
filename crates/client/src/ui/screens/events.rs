//! What happened, since the game started.

use bevy::prelude::*;

use super::frame::*;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::state::resources::{NotificationKind, NotificationState, PastEvent};
use crate::states::Overlay;
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

const FAMILIES: [(&str, Key); 7] = [
    ("bouclier", Key::Attacks),
    ("gens", Key::People),
    ("marteau", Key::Production),
    ("pieces", Key::Trade),
    ("maison", Key::Buildings),
    ("brume", Key::WeatherAndMist),
    ("arbreg", Key::Families),
];

#[derive(PartialEq)]
pub struct Events {
    /// The latest first.
    pub past: Vec<PastEvent>,
    pub chosen: usize,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Events>)>,
    nav: Res<Nav>,
    overlay: Res<State<Overlay>>,
    mut news: ResMut<NotificationState>,
) {
    let open = *overlay.get() == Overlay::Events;
    if open && news.unread > 0 {
        news.unread = 0;
    }
    let events = open.then(|| Events {
        past: news.past.iter().rev().cloned().collect(),
        chosen: nav.at(Group::Event),
    });
    show(&mut commands, &mut kit, &drawn, events);
}

fn look(kind: NotificationKind) -> (&'static str, Color) {
    match kind {
        NotificationKind::Error => ("alerte", theme::ALERT),
        NotificationKind::Success => ("ok", theme::GOOD),
        NotificationKind::Info => ("cloche", theme::LINE_STRONG),
    }
}

impl Region for Events {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        wide(p, kit).with_children(|p| {
            columns(p).with_children(|p| {
                p.spawn(Node {
                    width: px(262),
                    flex_shrink: 0.0,
                    ..column(6.0)
                })
                .with_children(|p| {
                    p.spawn(theme.title(Key::Events, theme::TITLE));
                    let all = format!("{}  {}", Key::Every.fr(), self.past.len());
                    p.spawn(row(0.0)).with_children(|p| {
                        button(p, &theme, ButtonLook::Active, Some("tout"), &all, 1.0);
                    });
                    for (icon, word) in FAMILIES {
                        fact(p, &theme, Some(icon), word, Key::Unknown);
                    }
                    note(p, &theme, Key::EventsLater);
                });
                main(p).with_children(|p| {
                    p.spawn(theme.title(Key::SinceStart, 23.0));
                    if self.past.is_empty() {
                        note(p, &theme, Key::NothingHappened);
                    }
                    scroll_list(p, "events").with_children(|p| {
                        for (i, event) in self.past.iter().enumerate() {
                            line(p, i == self.chosen, 55.0)
                                .insert(Go::Tab(Group::Event, i))
                                .with_children(|p| {
                                    sign(p, kit, event.kind, 40.0);
                                    p.spawn((
                                        Node {
                                            flex_grow: 1.0,
                                            flex_basis: px(0),
                                            max_height: px(44),
                                            overflow: Overflow::clip(),
                                            ..default()
                                        },
                                        children![theme.text(event.message.clone(), theme::TEXT)],
                                    ));
                                    p.spawn(theme.text(event.hour.clone(), theme::MUTED));
                                });
                        }
                    });
                });
                block(p, 360.0).with_children(|p| match self.past.get(self.chosen) {
                    Some(event) => {
                        sign(p, kit, event.kind, 84.0);
                        p.spawn(theme.text(event.hour.clone(), theme::MUTED));
                        p.spawn(theme.text(event.message.clone(), theme::TEXT));
                    }
                    None => note(p, &theme, Key::AnswersLater),
                });
            });
        });
    }
}

fn sign(p: &mut ChildSpawnerCommands, kit: &Kit, kind: NotificationKind, size: f32) {
    let (icon, color) = look(kind);
    p.spawn((
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(color),
        children![kit.theme.icon(icon, size * 0.6, Color::WHITE)],
    ));
}
