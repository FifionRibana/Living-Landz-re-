//! What the player chooses for themselves.

use bevy::prelude::*;
use shared::protocol::messages::DebugTimeMsg;

use super::frame::*;
use super::orders::Order;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::networking::client::game_client::SendDebugTime;
use crate::rendering::weather::{KINDS, Weather};
use crate::state::resources::GameDataCache;
use crate::states::{GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const TINTS: [u32; 5] = [0, 15, 30, 50, 100];
/// 30 %, as the charter wants.
pub const DEFAULT_TINT: usize = 2;
const SPEEDS: [u64; 4] = [1, 10, 100, 1000];
/// In percent, the first one unless asked.
const STRENGTHS: [u32; 4] = [100, 75, 50, 25];

#[derive(PartialEq)]
pub struct Settings {
    pub reduced: bool,
    pub values: bool,
    pub tint: usize,
    /// How many times faster the actions run, in dev mode only.
    pub speed: Option<u64>,
    /// The weather, its strength, day or night: which one is lit.
    pub sky: [usize; 3],
}

pub(super) fn dye(nav: Res<Nav>, mut theme: ResMut<Theme>) {
    let [first, second] = theme::EMBLEM;
    let tint = TINTS[nav.at(Group::Tint)] as f32 / 100.0;
    let fabric = theme::fabric_color(first, second, tint);
    if theme.fabric != fabric {
        theme.fabric = fabric;
    }
}

pub(super) fn follow_weather(nav: Res<Nav>, mut weather: ResMut<Weather>) {
    weather.set_if_neq(Weather {
        kind: nav.at(Group::Weather),
        strength: STRENGTHS[nav.at(Group::WeatherStrength)] as f32 / 100.0,
        night: nav.at(Group::Night) == 1,
    });
}

/// The server does not answer: keep what was asked.
pub(super) fn follow_speed(
    mut asked: MessageReader<SendDebugTime>,
    mut game: ResMut<GameDataCache>,
) {
    for ask in asked.read() {
        if let DebugTimeMsg::Speed(factor) = ask.0 {
            game.speed_factor = factor;
        }
    }
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Settings>)>,
    nav: Res<Nav>,
    game: Res<GameDataCache>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Settings && *overlay.get() != Overlay::Events;
    let screen = open.then(|| Settings {
        reduced: nav.reduced,
        values: nav.values,
        tint: nav.at(Group::Tint),
        speed: game.dev_mode.then_some(game.speed_factor),
        sky: [Group::Weather, Group::WeatherStrength, Group::Night].map(|group| nav.at(group)),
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
                scroll_list(p, "settings").with_children(|p| {
                    p.spawn(Node {
                        flex_shrink: 0.0,
                        ..column(theme::GAP)
                    })
                    .with_children(|p| {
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
                        if let Some(speed) = self.speed {
                            section(p, &theme, Key::Debug, |p| {
                                p.spawn(theme.bold(Key::ActionSpeed, 15.0, theme::TEXT));
                                let words = SPEEDS.map(|speed| format!("× {speed}"));
                                let words = words.each_ref().map(String::as_str);
                                // None is lit when the server started with another one.
                                let active = SPEEDS.iter().position(|s| *s == speed);
                                segmented(p, &theme, &words, active.unwrap_or(SPEEDS.len()), |i| {
                                    Order::Speed(SPEEDS[i])
                                });
                                note(p, &theme, Key::ActionSpeedNote);

                                let [kind, strength, night] = self.sky;
                                p.spawn(theme.bold(Key::Weather, 15.0, theme::TEXT));
                                let words = KINDS.map(|(name, _)| name.fr());
                                for (line, words) in words.chunks(5).enumerate() {
                                    let lit = kind.checked_sub(5 * line).unwrap_or(words.len());
                                    segmented(p, &theme, words, lit, |i| Go::Tab(Group::Weather, 5 * line + i));
                                }
                                let words = STRENGTHS.map(|strength| format!("{strength} %"));
                                let words = words.each_ref().map(String::as_str);
                                segmented(p, &theme, &words, strength, |i| Go::Tab(Group::WeatherStrength, i));
                                let words = [Key::Day.fr(), Key::Night.fr()];
                                segmented(p, &theme, &words, night, |i| Go::Tab(Group::Night, i));
                                note(p, &theme, Key::WeatherNote);
                            });
                        }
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
