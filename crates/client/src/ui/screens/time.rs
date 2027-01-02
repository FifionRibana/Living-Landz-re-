//! The season, the hour, the moon, and later what they change.

use bevy::prelude::*;
use shared::atlas::MoonAtlas;

use super::clock::{Now, Season};
use super::frame::*;
use super::{Drawn, Go, Kit, Region, show};
use crate::state::resources::{GameTimeConfig, Wildlife};
use crate::states::Overlay;
use crate::ui::text::{self, Key};
use crate::ui::theme;
use crate::ui::widgets::*;

#[derive(PartialEq)]
pub struct TimePanel {
    pub now: Now,
    /// The season after this one, and in how many days.
    pub next: (Season, u32),
    pub moon: Option<Handle<Image>>,
    /// The moon of the wolves.
    pub wolves: bool,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<TimePanel>)>,
    overlay: Res<State<Overlay>>,
    time: Res<GameTimeConfig>,
    moons: Res<MoonAtlas>,
    wildlife: Res<Wildlife>,
) {
    let panel = (*overlay.get() == Overlay::Time).then(|| {
        let now = Now::get(&time);
        TimePanel {
            now,
            next: super::clock::next_season(),
            moon: moons.get_handle(now.moon).cloned(),
            wolves: wildlife.0.wolf_moon,
        }
    });
    show(&mut commands, &mut kit, &drawn, panel);
}

impl Region for TimePanel {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        side(p, kit).with_children(|p| {
            p.spawn(row(10.0)).with_children(|p| {
                p.spawn(theme.title(self.now.season.name(), theme::TITLE));
                spacer(p);
                let date = format!("{} {}", self.now.day, text::month(self.now.month));
                p.spawn(theme.text(date, theme::MUTED));
                close_button(p, &theme).insert(Go::Side(Overlay::Time));
            });
            // The day, with a mark at the present hour.
            well(
                p,
                Node {
                    height: px(26),
                    ..default()
                },
            )
            .with_child((
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(self.now.hour as f32 / 24.0 * 100.0),
                    width: px(3),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(theme::ACCENT),
            ));
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                ..row(0.0)
            })
            .with_children(|p| {
                let unknown = Key::Unknown.fr();
                p.spawn(theme.text(Key::Sunrise.with(unknown), theme::MUTED));
                p.spawn(theme.bold(format!("{} h", self.now.hour), 14.0, theme::TEXT));
                p.spawn(theme.text(Key::Sunset.with(unknown), theme::MUTED));
            });
            p.spawn(row(10.0)).with_children(|p| {
                if let Some(moon) = &self.moon {
                    p.spawn((
                        ImageNode::new(moon.clone()),
                        Node {
                            width: px(32),
                            height: px(32),
                            ..default()
                        },
                    ));
                }
                let name = if self.wolves { Key::WolfMoon.fr() } else { text::moon(self.now.moon) };
                p.spawn(theme.text(name, theme::TEXT));
            });
            if self.wolves {
                note(p, &theme, Key::WolfMoonMeans);
            }
            for (icon, what) in [
                ("pousse", Key::Crops),
                ("flamme", Key::Firewood),
                ("usure", Key::Roofs),
                ("stock", Key::FoodKeeps),
                ("gel", Key::Ice),
            ] {
                fact(p, &theme, Some(icon), what, Key::Unknown);
            }
            note(p, &theme, Key::SeasonLater);
            let (season, days) = self.next;
            let word = format!("{} {}", season.name().fr(), Key::InSomeDays.with(days));
            p.spawn(theme.bold(word, 15.0, theme::TEXT));
            p.spawn(row(6.0)).with_children(|p| {
                for season in Season::ALL {
                    let lit = season == self.now.season;
                    mark(p, kit, season.icon(), season.name(), lit);
                }
                spacer(p);
                mark(p, kit, "soleil", Key::Day, self.now.is_day());
                mark(p, kit, "nuit", Key::Night, !self.now.is_day());
            });
        });
    }
}

/// A sign lit when it is the present one.
fn mark(p: &mut ChildSpawnerCommands, kit: &Kit, icon: &str, tip: Key, lit: bool) {
    let (ground, ink) = if lit {
        (theme::ACTIVE, theme::ON_ACTIVE)
    } else {
        (theme::QUIET, theme::TEXT)
    };
    p.spawn((
        Node {
            width: px(48),
            height: px(theme::TARGET),
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
            ..row(0.0)
        },
        BackgroundColor(ground),
        Interaction::default(),
        Tooltip(tip.into()),
        children![kit.theme.icon(icon, 21.0, ink)],
    ));
}
