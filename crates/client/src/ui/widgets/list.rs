use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use super::{Choice, column, row};
use crate::ui::theme::{self, Theme};

/// A list the wheel scrolls. Its parent must bound its height.
#[derive(Component)]
pub struct ScrollList;

pub fn scroll_list<'a>(parent: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    parent.spawn((
        ScrollList,
        Node {
            overflow: Overflow::scroll_y(),
            flex_grow: 1.0,
            flex_basis: px(0),
            min_height: px(0),
            ..column(0.0)
        },
    ))
}

/// Column titles, each a `Choice`: click to sort. `columns` gives titles and widths.
pub fn table_header(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    columns: &[(&str, f32)],
    sorted: usize,
) {
    let node = Node {
        border: px(1).bottom(),
        flex_shrink: 0.0,
        ..row(0.0)
    };
    super::well(parent, node)
        .insert(BorderColor::all(theme::LINE_STRONG))
        .with_children(|p| {
            for (i, (title, width)) in columns.iter().enumerate() {
                let color = if i == sorted {
                    theme::TEXT
                } else {
                    theme::MUTED
                };
                let mut cell = p.spawn((
                    Button,
                    Choice(i),
                    Node {
                        width: px(*width),
                        height: px(theme::TARGET),
                        ..row(5.0)
                    },
                    children![theme.bold(*title, 14.0, color)],
                ));
                if i == sorted {
                    cell.with_child(theme.icon("tri", 9.0, theme::TEXT));
                }
            }
        });
}

/// A line of 55 px; fill it with `cell`s of the header's widths.
pub fn table_row<'a>(parent: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    parent.spawn((
        Node {
            height: px(55),
            flex_shrink: 0.0,
            border: px(1).bottom(),
            ..row(0.0)
        },
        BorderColor::all(theme::LINE),
    ))
}

pub fn cell<'a>(parent: &'a mut ChildSpawnerCommands, width: f32) -> EntityCommands<'a> {
    parent.spawn(Node {
        width: px(width),
        ..row(10.0)
    })
}

/// Bevy clamps the drawn offset, not the stored one: clamp here so the list never sticks.
pub(super) fn scroll_lists(
    mut wheel: MessageReader<MouseWheel>,
    window: Single<&Window>,
    mut lists: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<ScrollList>>,
) {
    let delta: f32 = wheel
        .read()
        .map(|w| {
            if w.unit == MouseScrollUnit::Line {
                w.y * 55.0
            } else {
                w.y
            }
        })
        .sum();
    let Some(cursor) = window.physical_cursor_position().filter(|_| delta != 0.0) else {
        return;
    };
    for (node, transform, mut position) in &mut lists {
        if node.contains_point(*transform, cursor) {
            let hidden = (node.content_size() - node.size()).y * node.inverse_scale_factor();
            position.y = (position.y - delta).clamp(0.0, hidden.max(0.0));
        }
    }
}
