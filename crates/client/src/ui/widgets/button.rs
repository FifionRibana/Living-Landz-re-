use bevy::prelude::*;

use super::row;
use crate::ui::theme::{self, Theme};

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonLook {
    /// The one main action, in the domain's color.
    Main,
    Quiet,
    /// The current tab or choice.
    Active,
    /// Laid straight on the map.
    Map,
    /// An icon alone, with no frame.
    Bare,
}

impl ButtonLook {
    /// Background at rest and under the cursor, edge, words.
    pub fn colors(self, theme: &Theme) -> (Color, Color, Color, Color) {
        match self {
            Self::Main => (
                theme.domain,
                theme.domain.lighter(0.05),
                theme.domain,
                Color::WHITE,
            ),
            Self::Quiet => (theme::QUIET, theme::LINE, theme::LINE_STRONG, theme::TEXT),
            Self::Active => (
                theme::ACTIVE,
                theme::ACTIVE,
                theme::ACTIVE,
                theme::ON_ACTIVE,
            ),
            Self::Map => (
                theme::SOLID,
                theme::SOLID.lighter(0.02),
                theme::SOLID,
                Color::WHITE,
            ),
            Self::Bare => (Color::NONE, theme::QUIET, Color::NONE, theme::TEXT),
        }
    }
}

/// Background at rest and under the cursor.
#[derive(Component)]
pub struct Hover(pub Color, pub Color);

/// Index of a button inside its group.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Choice(pub usize);

/// What a counter's button adds.
#[derive(Component, Clone, Copy)]
pub struct Step(pub i32);

/// `label` may be empty. `grow` shares the free width of the row; 0 keeps the button tight.
pub fn button<'a>(
    parent: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    look: ButtonLook,
    icon: Option<&str>,
    label: &str,
    grow: f32,
) -> EntityCommands<'a> {
    let (rest, over, border, ink) = look.colors(theme);
    let padding = if label.is_empty() { 8.0 } else { 14.0 };
    let mut button = parent.spawn((
        Button,
        Hover(rest, over),
        Node {
            height: px(if look == ButtonLook::Map {
                46.0
            } else {
                theme::TARGET
            }),
            min_width: px(theme::TARGET),
            flex_grow: grow,
            flex_basis: if grow > 0.0 { px(0) } else { auto() },
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(px(padding)),
            border: px(1).all(),
            border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
            ..row(10.0)
        },
        BackgroundColor(rest),
        BorderColor::all(border),
    ));
    button.with_children(|p| {
        if let Some(icon) = icon {
            let size = if look == ButtonLook::Map { 24.0 } else { 19.0 };
            p.spawn(theme.icon(icon, size, ink));
        }
        if !label.is_empty() {
            p.spawn((theme.bold(label, 15.0, ink), TextLayout::new_with_no_wrap()));
        }
    });
    button
}

pub fn close_button<'a>(parent: &'a mut ChildSpawnerCommands, theme: &Theme) -> EntityCommands<'a> {
    button(parent, theme, ButtonLook::Bare, Some("fermer"), "", 0.0)
}

/// Tabs as `(icon, word)`: only the active one shows its word. `mark` gives what each carries.
pub fn tabs<B: Bundle>(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    items: &[(&str, &str)],
    active: usize,
    mark: impl Fn(usize) -> B,
) {
    parent.spawn(row(4.0)).with_children(|p| {
        for (i, (icon, word)) in items.iter().enumerate() {
            let (look, word_shown) = if i == active {
                (ButtonLook::Active, *word)
            } else {
                (ButtonLook::Quiet, "")
            };
            let mut tab = button(p, theme, look, Some(icon), word_shown, 0.0);
            tab.insert(mark(i));
            if i != active {
                tab.insert(super::Tooltip(word.to_string()));
            }
        }
    });
}

/// Joined choices sharing the width. `mark` gives what each carries.
pub fn segmented<B: Bundle>(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    items: &[&str],
    active: usize,
    mark: impl Fn(usize) -> B,
) {
    parent.spawn(row(0.0)).with_children(|p| {
        for (i, word) in items.iter().enumerate() {
            let look = if i == active {
                ButtonLook::Active
            } else {
                ButtonLook::Quiet
            };
            button(p, theme, look, None, word, 1.0).insert(mark(i));
        }
    });
}

/// − n +. The buttons carry `Step`.
pub fn counter(parent: &mut ChildSpawnerCommands, theme: &Theme, value: i32) {
    parent.spawn(row(0.0)).with_children(|p| {
        button(p, theme, ButtonLook::Quiet, None, "−", 0.0).insert(Step(-1));
        p.spawn((
            Node {
                min_width: px(34),
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![theme.bold(value.to_string(), 15.0, theme::TEXT)],
        ));
        button(p, theme, ButtonLook::Quiet, None, "+", 0.0).insert(Step(1));
    });
}

/// On or off, 50 × 30 inside a 44 px target.
pub fn switch<'a>(parent: &'a mut ChildSpawnerCommands, on: bool) -> EntityCommands<'a> {
    let side = if on {
        JustifyContent::End
    } else {
        JustifyContent::Start
    };
    parent.spawn((
        Button,
        Node {
            height: px(theme::TARGET),
            ..row(0.0)
        },
        children![(
            Node {
                width: px(50),
                height: px(30),
                padding: px(3).all(),
                justify_content: side,
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(if on { theme::GOOD } else { theme::LINE_STRONG }),
            children![(
                Node {
                    width: px(24),
                    height: px(24),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::WHITE),
            )],
        )],
    ))
}

pub(super) fn hover_buttons(
    mut buttons: Query<(&Interaction, &Hover, &mut BackgroundColor), Changed<Interaction>>,
) {
    for (interaction, hover, mut color) in &mut buttons {
        color.0 = if *interaction == Interaction::None {
            hover.0
        } else {
            hover.1
        };
    }
}
