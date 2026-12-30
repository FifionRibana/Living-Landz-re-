//! The market: goods and people to hire. The server sends nothing of it yet.

use bevy::prelude::*;

use super::frame::*;
use super::production::words;
use super::{Drawn, Group, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

#[derive(PartialEq)]
pub struct Market {
    pub tab: usize,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Market>)>,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Market && *overlay.get() != Overlay::Events;
    let screen = open.then(|| Market {
        tab: nav.at(Group::Market),
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

impl Region for Market {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let (title, here, there) = if self.tab == 0 {
            (Key::Convoy, Key::GoodsLater, Key::ConvoyLater)
        } else {
            (Key::Recruit, Key::RecruitsLater, Key::RecruitLater)
        };
        wide(p, kit).with_children(|p| {
            columns(p).with_children(|p| {
                main(p).with_children(|p| {
                    p.spawn(row(6.0)).with_children(|p| {
                        let tabs = [Key::Goods, Key::PeopleToHire];
                        words(p, &theme, Group::Market, &tabs, self.tab);
                    });
                    block(p, 0.0).with_children(|p| {
                        if self.tab == 0 {
                            p.spawn(row(0.0)).with_children(|p| {
                                for (icon, width) in [
                                    ("commerce", 250.0),
                                    ("stock", 130.0),
                                    ("etoile", 140.0),
                                    ("pers", 90.0),
                                    ("pieces", 90.0),
                                ] {
                                    cell(p, width).with_child(theme.icon(icon, 16.0, theme::MUTED));
                                }
                            });
                            rule(p);
                        }
                        note(p, &theme, here);
                    });
                });
                block(p, 360.0).with_children(|p| {
                    p.spawn(theme.title(title, 23.0));
                    note(p, &theme, there);
                });
            });
        });
    }
}
