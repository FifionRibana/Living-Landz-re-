//! What the player chooses for themselves.

use bevy::prelude::*;

use super::frame::*;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const TINTS: [u32; 5] = [0, 15, 30, 50, 100];
/// 30 %, as the charter wants.
pub const DEFAULT_TINT: usize = 2;

#[derive(PartialEq)]
pub struct Settings {
    pub reduced: bool,
    pub values: bool,
    pub tint: usize,
}

pub(super) fn dye(nav: Res<Nav>, mut theme: ResMut<Theme>) {
    let [first, second] = theme::EMBLEM;
    let tint = TINTS[nav.at(Group::Tint)] as f32 / 100.0;
    let fabric = theme::fabric_color(first, second, tint);
    if theme.fabric != fabric {
        theme.fabric = fabric;
    }
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Settings>)>,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Settings && *overlay.get() != Overlay::Events;
    let screen = open.then(|| Settings {
        reduced: nav.reduced,
        values: nav.values,
        tint: nav.at(Group::Tint),
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

impl Region for Settings {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        wide(p, kit).with_children(|p| {
            p.spawn(theme.title(Key::Settings, theme::TITLE));
            columns(p).with_children(|p| {
                main(p).with_children(|p| {
                    section(p, &theme, Key::FabricTint, |p| {
                        let words = TINTS.map(|tint| format!("{tint} %"));
                        let words = words.each_ref().map(String::as_str);
                        segmented(p, &theme, &words, self.tint, |i| Go::Tab(Group::Tint, i));
                        note(p, &theme, Key::TintLater);
                    });
                    section(p, &theme, Key::Language, |p| {
                        p.spawn(row(0.0)).with_children(|p| {
                            button(p, &theme, ButtonLook::Active, None, Key::French.fr(), 0.0);
                        });
                        note(p, &theme, Key::LanguagesLater);
                    });
                    section(p, &theme, Key::HoursShown, |p| {
                        p.spawn(row(0.0)).with_children(|p| {
                            button(
                                p,
                                &theme,
                                ButtonLook::Active,
                                None,
                                Key::LocalTime.fr(),
                                0.0,
                            );
                        });
                        note(p, &theme, Key::ServerTimeLater);
                    });
                });
                main(p).with_children(|p| {
                    section(p, &theme, Key::Display, |p| {
                        for (name, what, on, go) in [
                            (Key::AlwaysValues, Key::LikeTheEye, self.values, Go::Values),
                            (Key::ReducedHeader, Key::MoreMap, self.reduced, Go::Reduce),
                        ] {
                            p.spawn(row(10.0)).with_children(|p| {
                                two_lines(p, &theme, name, what);
                                switch(p, on).insert(go);
                            });
                        }
                        note(p, &theme, Key::DarkNightLater);
                    });
                    section(p, &theme, Key::Notifications, |p| {
                        note(p, &theme, Key::NotificationsLater);
                    });
                });
            });
        });
    }
}

fn section(
    p: &mut ChildSpawnerCommands,
    theme: &Theme,
    title: Key,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let node = Node {
        padding: px(14).all(),
        ..column(theme::GAP)
    };
    well(p, node).with_children(|p| {
        p.spawn(theme.title(title, 21.0));
        fill(p);
    });
}
