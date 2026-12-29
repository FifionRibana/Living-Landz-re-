use bevy::prelude::*;

use crate::ui::theme::{self, Theme};

/// Words shown under a node while the cursor is on it.
#[derive(Component)]
pub struct Tooltip(pub String);

/// The words on screen, and the node they belong to.
#[derive(Component)]
pub(super) struct TooltipBox(Entity);

pub(super) fn show_tooltip(
    mut commands: Commands,
    theme: Res<Theme>,
    window: Single<&Window>,
    nodes: Query<(
        Entity,
        &Interaction,
        &Tooltip,
        &ComputedNode,
        &UiGlobalTransform,
    )>,
    shown: Query<(Entity, &TooltipBox)>,
) {
    let hovered = nodes.iter().find(|node| *node.1 == Interaction::Hovered);
    // A node may disappear under the cursor: its words go with it.
    let wanted = hovered.map(|node| node.0);
    if shown.iter().next().map(|(_, shown)| shown.0) == wanted {
        return;
    }
    for (entity, _) in &shown {
        commands.entity(entity).despawn();
    }
    if let Some((owner, _, tooltip, node, transform)) = hovered {
        let scale = node.inverse_scale_factor();
        let (center, half) = (transform.translation * scale, node.size() * scale / 2.0);
        // Grow towards the middle of the window, never out of it.
        let (width, height) = (window.width(), window.height());
        let mut place = Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(9), px(5)),
            border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
            max_width: px(320),
            ..default()
        };
        if center.x < width / 2.0 {
            place.left = px(center.x - half.x);
        } else {
            place.right = px(width - center.x - half.x);
        }
        if center.y < height * 0.8 {
            place.top = px(center.y + half.y + 6.0);
        } else {
            place.bottom = px(height - center.y + half.y + 6.0);
        }
        commands.spawn((
            TooltipBox(owner),
            place,
            BackgroundColor(theme::SOLID),
            GlobalZIndex(1000),
            Pickable::IGNORE,
            children![theme.text(tooltip.0.clone(), Color::WHITE)],
        ));
    }
}
