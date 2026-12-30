//! The pieces every screen is built from.

use bevy::prelude::*;

use super::Kit;
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

/// One of the seven screens, over the map.
pub fn wide<'a>(p: &'a mut ChildSpawnerCommands, kit: &Kit) -> EntityCommands<'a> {
    let node = Node {
        position_type: PositionType::Absolute,
        left: px(12),
        right: px(12),
        top: px(70),
        bottom: px(10),
        ..default()
    };
    panel(p, &kit.fabrics, node)
}

/// A panel on the right of the map.
pub fn side<'a>(p: &'a mut ChildSpawnerCommands, kit: &Kit) -> EntityCommands<'a> {
    let node = Node {
        position_type: PositionType::Absolute,
        right: px(12),
        top: px(71),
        width: px(super::sheet::WIDTH),
        max_height: vh(88),
        ..default()
    };
    panel(p, &kit.fabrics, node)
}

/// Columns that fill what is left of a screen.
pub fn columns<'a>(p: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    p.spawn(Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        min_height: px(0),
        column_gap: px(14),
        ..default()
    })
}

/// A column that shares the free width.
pub fn main<'a>(p: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    p.spawn(Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        min_width: px(0),
        ..column(theme::GAP)
    })
}

/// A darker block, titled or not. A width of 0 shares what is free.
pub fn block<'a>(p: &'a mut ChildSpawnerCommands, width: f32) -> EntityCommands<'a> {
    let node = Node {
        width: if width > 0.0 { px(width) } else { auto() },
        flex_grow: if width > 0.0 { 0.0 } else { 1.0 },
        flex_basis: if width > 0.0 { auto() } else { px(0) },
        flex_shrink: 0.0,
        min_height: px(0),
        padding: px(14).all(),
        ..column(theme::GAP)
    };
    well(p, node)
}

/// Says in a few words what will come in an empty place.
pub fn note(p: &mut ChildSpawnerCommands, theme: &Theme, words: Key) {
    p.spawn(theme.text(words, theme::MUTED));
}

/// An icon, a name, and its value on the right.
pub fn fact(
    p: &mut ChildSpawnerCommands,
    theme: &Theme,
    icon: Option<&str>,
    name: impl Into<String>,
    value: impl Into<String>,
) {
    p.spawn((
        Node {
            min_height: px(31),
            border: px(1).bottom(),
            flex_shrink: 0.0,
            ..row(10.0)
        },
        BorderColor::all(theme::LINE),
    ))
    .with_children(|p| {
        if let Some(icon) = icon {
            p.spawn(theme.icon(icon, 17.0, theme::TEXT));
        }
        p.spawn(theme.text(name, theme::TEXT));
        spacer(p);
        p.spawn(theme.bold(value, 15.0, theme::TEXT));
    });
}

pub fn spacer(p: &mut ChildSpawnerCommands) {
    p.spawn(Node {
        flex_grow: 1.0,
        ..default()
    });
}

/// A small title with its icon, at the top of a block.
pub fn heading(p: &mut ChildSpawnerCommands, theme: &Theme, icon: &str, words: Key) {
    p.spawn((
        row(8.0),
        children![
            theme.icon(icon, 16.0, theme::MUTED),
            theme.text(words, theme::MUTED)
        ],
    ));
}

/// A line of a list that leads somewhere, lit when it is the one shown.
pub fn line<'a>(p: &'a mut ChildSpawnerCommands, lit: bool, height: f32) -> EntityCommands<'a> {
    let rest = if lit { theme::LINE } else { Color::NONE };
    p.spawn((
        Button,
        Hover(rest, theme::LINE),
        BackgroundColor(rest),
        BorderColor::all(theme::LINE),
        Node {
            height: px(height),
            flex_shrink: 0.0,
            padding: px(8).horizontal(),
            border: px(1).bottom(),
            ..row(10.0)
        },
    ))
}

/// A name and what goes with it, one above the other.
pub fn two_lines(
    p: &mut ChildSpawnerCommands,
    theme: &Theme,
    name: impl Into<String>,
    under: impl Into<String>,
) {
    p.spawn((
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            overflow: Overflow::clip(),
            ..column(-1.0)
        },
        children![
            (
                theme.bold(name, 15.0, theme::TEXT),
                TextLayout::new_with_no_wrap()
            ),
            (
                theme.text(under, theme::MUTED),
                TextLayout::new_with_no_wrap()
            )
        ],
    ));
}
