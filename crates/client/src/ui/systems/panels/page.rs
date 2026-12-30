//! What the screens before the game share: the picture behind, a panel in the middle.

use bevy::prelude::*;

use crate::ui::screens::Kit;
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

pub fn page(
    p: &mut ChildSpawnerCommands,
    kit: &mut Kit,
    width: f32,
    fill: impl FnOnce(&mut ChildSpawnerCommands, &mut Kit),
) {
    p.spawn((
        ImageNode::new(kit.theme.image("ui/backgrounds/login.jpg")),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ))
    .with_children(|p| {
        let node = Node {
            width: px(width),
            ..default()
        };
        panel(p, &kit.fabrics, node).with_children(|p| {
            p.spawn(Node {
                padding: px(14).all(),
                ..column(theme::GAP)
            })
            .with_children(|p| fill(p, kit));
        });
    });
}

/// Back and validate, at the bottom of a page.
pub fn back_or_validate(
    p: &mut ChildSpawnerCommands,
    kit: &Kit,
    back: impl Component,
    validate: impl Component,
) {
    p.spawn(Node {
        margin: px(8).top(),
        ..row(theme::GAP)
    })
    .with_children(|p| {
        let look = ButtonLook::Quiet;
        button(p, &kit.theme, look, None, Key::Back.fr(), 1.0).insert(back);
        let look = ButtonLook::Main;
        button(p, &kit.theme, look, None, Key::Validate.fr(), 1.0).insert(validate);
    });
}

/// The square where the chosen images pile up.
pub fn preview<'a>(p: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    let node = Node {
        width: px(270),
        height: px(270),
        overflow: Overflow::clip(),
        border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
        ..default()
    };
    well(p, node)
}

/// One of the piled images. A later one is drawn over the ones before.
pub fn layer(image: Handle<Image>) -> impl Bundle {
    (
        ImageNode::new(image),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
    )
}

/// The full screen that holds a page, until `state` ends.
pub fn root<S: States>(state: S) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        DespawnOnExit(state),
    )
}
