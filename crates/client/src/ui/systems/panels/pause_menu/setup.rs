use bevy::prelude::*;

use crate::states::Overlay;
use crate::ui::screens::Kit;
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

#[derive(Component)]
pub struct ResumeButton;

#[derive(Component)]
pub struct DisconnectButton;

pub fn setup_pause_menu(mut commands: Commands, mut kit: Kit) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(100),
            DespawnOnExit(Overlay::PauseMenu),
        ))
        .with_children(|p| pause(p, &mut kit));
}

/// The menu over the darkened game, which it keeps from being clicked.
pub fn pause(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = &kit.theme;
    p.spawn((
        Node {
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(theme::WELL),
        Interaction::default(),
        bevy::ui::FocusPolicy::Block,
    ))
    .with_children(|p| {
        let node = Node {
            width: px(320),
            ..default()
        };
        panel(p, &kit.fabrics, node).with_children(|p| {
            p.spawn(theme.title(Key::Pause, theme::BIG_TITLE));
            p.spawn(row(0.0)).with_children(|p| {
                button(p, theme, ButtonLook::Main, None, Key::Resume.fr(), 1.0)
                    .insert(ResumeButton);
            });
            p.spawn(row(0.0)).with_children(|p| {
                button(p, theme, ButtonLook::Quiet, None, Key::Disconnect.fr(), 1.0)
                    .insert(DisconnectButton);
            });
        });
    });
}
