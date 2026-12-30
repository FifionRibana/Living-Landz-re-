use bevy::prelude::*;
use bevy_ui_text_input::{TextInputMode, TextInputNode, TextInputPrompt};

use super::{ButtonLook, button, row};
use crate::ui::theme::{self, Theme};

/// The text input itself, to put in a frame that pads it.
pub fn input(theme: &Theme, prompt: &str) -> impl Bundle {
    let (_, font, color) = theme.text("", theme::TEXT);
    (
        TextInputNode {
            mode: TextInputMode::SingleLine,
            clear_on_submit: false,
            ..default()
        },
        TextInputPrompt {
            text: prompt.into(),
            color: Some(theme::MUTED),
            ..default()
        },
        font,
        color,
        Node {
            width: percent(100),
            ..default()
        },
    )
}

/// A name and the framed text input under it, which carries `mark`.
pub fn field(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    name: impl Into<String>,
    mark: impl Bundle,
) {
    parent.spawn(theme.text(name, theme::MUTED));
    parent.spawn((
        Node {
            height: px(theme::TARGET),
            flex_shrink: 0.0,
            padding: UiRect::axes(px(11), px(9)),
            border: px(1).all(),
            border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
            ..default()
        },
        BorderColor::all(theme::LINE_STRONG),
        BackgroundColor(theme::QUIET),
        children![(input(theme, ""), mark)],
    ));
}

/// A line that goes through the values of one thing: what it is, back, where it stands, next.
pub fn chooser(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    icon: &str,
    name: impl Into<String>,
    value: impl Into<String>,
    marks: (impl Bundle, impl Bundle, impl Bundle),
) {
    parent
        .spawn((
            Node {
                height: px(58),
                flex_shrink: 0.0,
                border: px(1).bottom(),
                ..row(theme::GAP)
            },
            BorderColor::all(theme::LINE),
        ))
        .with_children(|p| {
            p.spawn(theme.icon(icon, 20.0, theme::TEXT));
            p.spawn((
                theme.bold(name, 15.0, theme::TEXT),
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
            ));
            button(p, theme, ButtonLook::Quiet, Some("fuite"), "", 0.0).insert(marks.0);
            p.spawn(Node {
                width: px(60),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_child((theme.bold(value, 15.0, theme::TEXT), marks.1));
            button(p, theme, ButtonLook::Quiet, Some("avance"), "", 0.0).insert(marks.2);
        });
}
