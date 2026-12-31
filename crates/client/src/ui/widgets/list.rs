use std::collections::HashMap;

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use super::{column, row};
use crate::ui::theme::{self, Theme};

/// A list the wheel scrolls. Its parent must bound its height. Drawn again under the same name,
/// it stays where it was.
#[derive(Component)]
pub struct ScrollList(String);

/// On a list: the top and the height of the line it must show, as soon as this line changes.
#[derive(Component)]
pub struct Reveal(pub f32, pub f32);

pub fn scroll_list<'a>(
    parent: &'a mut ChildSpawnerCommands,
    name: impl Into<String>,
) -> EntityCommands<'a> {
    parent.spawn((
        ScrollList(name.into()),
        Node {
            overflow: Overflow::scroll_y(),
            flex_grow: 1.0,
            flex_basis: px(0),
            min_height: px(0),
            ..column(0.0)
        },
    ))
}

/// Column titles: click to sort. `columns` gives titles and widths, `mark` what each carries.
pub fn table_header<B: Bundle>(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    columns: &[(&str, f32)],
    sorted: usize,
    mark: impl Fn(usize) -> B,
) {
    let node = Node {
        border: px(1).bottom(),
        padding: px(11).left(),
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
                    mark(i),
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
            padding: px(11).left(),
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
    mut lists: Query<(
        Ref<ScrollList>,
        &ComputedNode,
        &UiGlobalTransform,
        &mut ScrollPosition,
        Option<&Reveal>,
    )>,
    mut kept: Local<HashMap<String, f32>>,
    mut revealed: Local<HashMap<String, f32>>,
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
    let cursor = window.physical_cursor_position().filter(|_| delta != 0.0);
    for (list, node, transform, mut position, reveal) in &mut lists {
        if list.is_added() {
            position.y = kept.get(&list.0).copied().unwrap_or(0.0);
        } else if cursor.is_some_and(|cursor| node.contains_point(*transform, cursor)) {
            let hidden = (node.content_size() - node.size()).y * node.inverse_scale_factor();
            position.y = (position.y - delta).clamp(0.0, hidden.max(0.0));
            kept.insert(list.0.clone(), position.y);
        }
        // The size is known one frame after the list is drawn.
        let height = node.size().y * node.inverse_scale_factor();
        if let Some(Reveal(top, line)) = reveal
            && height > 0.0
            && revealed.insert(list.0.clone(), *top) != Some(*top)
        {
            position.y = position.y.clamp((top + line - height).max(0.0), *top);
            kept.insert(list.0.clone(), position.y);
        }
    }
}
