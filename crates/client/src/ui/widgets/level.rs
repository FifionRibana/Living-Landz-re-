use bevy::prelude::*;

use super::row;
use crate::ui::theme::{self, Theme};

#[derive(Clone, Copy)]
pub enum Scale {
    Quality,
    State,
    Satisfaction,
}

/// Five marks, `value` of them lit. Halves are allowed.
pub fn level<'a>(
    parent: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    scale: Scale,
    value: f32,
) -> EntityCommands<'a> {
    const SIZE: f32 = 17.0;
    let (icon, color) = match scale {
        Scale::Quality => ("etoile", theme::ACCENT),
        Scale::State => ("hexagone", theme::GOOD),
        Scale::Satisfaction => ("joie", theme::GOOD),
    };
    let mut marks = parent.spawn(row(0.0));
    marks.with_children(|p| {
        for i in 0..5 {
            let lit = ((value - i as f32).clamp(0.0, 1.0) * 2.0).round() / 2.0;
            p.spawn(theme.icon(icon, SIZE, theme::LINE_STRONG))
                .with_child((
                    Node {
                        width: percent(lit * 100.0),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    children![theme.icon(icon, SIZE, color)],
                ));
        }
    });
    marks
}

/// A bar filled from 0 to 1.
pub fn gauge<'a>(
    parent: &'a mut ChildSpawnerCommands,
    value: f32,
    color: Color,
) -> EntityCommands<'a> {
    parent.spawn((
        Node {
            height: px(5),
            align_self: AlignSelf::Stretch,
            ..default()
        },
        BackgroundColor(theme::LINE_STRONG),
        children![(
            Node {
                width: percent(value.clamp(0.0, 1.0) * 100.0),
                ..default()
            },
            BackgroundColor(color),
        )],
    ))
}
