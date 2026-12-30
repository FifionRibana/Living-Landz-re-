//! Letters and reports, and later the talk of those nearby.

use bevy::prelude::*;

use super::frame::*;
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

const TABS: [(Key, Key); 4] = [
    (Key::Every, Key::MessagesLater),
    (Key::Letters, Key::LettersLater),
    (Key::Reports, Key::ReportsLater),
    (Key::Nearby, Key::NearbyLater),
];

#[derive(PartialEq)]
pub struct Messages {
    pub tab: usize,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Messages>)>,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let open = *view.get() == GameView::Messages && *overlay.get() != Overlay::Events;
    let screen = open.then(|| Messages {
        tab: nav.at(Group::Messages),
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

impl Region for Messages {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let (title, later) = TABS[self.tab.min(3)];
        wide(p, kit).with_children(|p| {
            columns(p).with_children(|p| {
                block(p, 400.0).with_children(|p| {
                    let words = TABS.map(|(word, _)| word.fr());
                    segmented(p, &theme, &words, self.tab, |i| Go::Tab(Group::Messages, i));
                    note(p, &theme, Key::NoMessage);
                });
                main(p).with_children(|p| {
                    p.spawn(theme.title(title, theme::TITLE));
                    rule(p);
                    note(p, &theme, later);
                });
            });
        });
    }
}
