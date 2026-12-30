use bevy::prelude::*;
use bevy::ui::FocusPolicy;

use super::{ButtonLook, button, close_button, column, row};
use crate::ui::fabric::Fabrics;
use crate::ui::theme::{self, Theme};

/// A piece of cloth in a column. It stops clicks from reaching the map.
pub fn panel<'a>(
    parent: &'a mut ChildSpawnerCommands,
    fabrics: &Fabrics,
    node: Node,
) -> EntityCommands<'a> {
    parent.spawn((
        MaterialNode(fabrics.panel.clone()),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(theme::GAP),
            padding: UiRect::all(px(theme::PADDING)),
            border_radius: BorderRadius::all(px(theme::RADIUS)),
            ..node
        },
        // Bevy's blur is the spread of the gaussian, half of the charter's.
        BoxShadow::new(theme::SHADOW, px(0), px(3), px(0), px(5)),
        Interaction::default(),
        FocusPolicy::Block,
        Pickable::default(),
    ))
}

/// A darker area inside a panel.
pub fn well<'a>(parent: &'a mut ChildSpawnerCommands, node: Node) -> EntityCommands<'a> {
    parent.spawn((node, BackgroundColor(theme::WELL)))
}

pub fn rule(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Node {
            height: px(1),
            align_self: AlignSelf::Stretch,
            ..default()
        },
        BackgroundColor(theme::LINE),
    ));
}

/// A small dark label: an hour, a number.
pub fn tag<'a>(
    parent: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    text: impl Into<String>,
) -> EntityCommands<'a> {
    label(parent, theme, text, theme::SOLID, Color::WHITE)
}

/// A golden count, on a tab or a button.
pub fn badge<'a>(
    parent: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    text: impl Into<String>,
) -> EntityCommands<'a> {
    label(parent, theme, text, theme::ACCENT, theme::ON_ACCENT)
}

fn label<'a>(
    parent: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    text: impl Into<String>,
    color: Color,
    on_color: Color,
) -> EntityCommands<'a> {
    parent.spawn((
        Node {
            padding: UiRect::axes(px(5), px(1)),
            border_radius: BorderRadius::all(px(2)),
            ..default()
        },
        BackgroundColor(color),
        children![theme.bold(text, theme::SMALL, on_color)],
    ))
}

/// What happens, and what to do about it. The buttons carry `Choice(0)` and `Choice(1)`.
pub fn alert<'a>(
    parent: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    fabrics: &Fabrics,
    icon: &str,
    title: &str,
    text: &str,
    answers: [&str; 2],
) -> EntityCommands<'a> {
    let mut alert = panel(
        parent,
        fabrics,
        Node {
            width: px(392),
            ..default()
        },
    );
    alert
        .insert(MaterialNode(fabrics.alert.clone()))
        .with_children(|p| {
            p.spawn(Node {
                align_items: AlignItems::Start,
                ..row(13.0)
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        width: px(56),
                        height: px(56),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        border_radius: BorderRadius::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(theme::ALERT),
                    children![theme.icon(icon, 36.0, Color::WHITE)],
                ));
                p.spawn((
                    Node {
                        flex_grow: 1.0,
                        ..column(0.0)
                    },
                    children![theme.title(title, 23.0), theme.text(text, theme::MUTED)],
                ));
                close_button(p, theme);
            });
            p.spawn(row(6.0)).with_children(|p| {
                for (i, answer) in answers.into_iter().enumerate() {
                    let look = if i == 0 {
                        ButtonLook::Main
                    } else {
                        ButtonLook::Quiet
                    };
                    let grow = if i == 0 { 2.0 } else { 1.0 };
                    button(p, theme, look, None, answer, grow).insert(super::Choice(i));
                }
            });
        });
    alert
}
