//! The charter's components. Each function spawns its entities and returns the root, so the
//! caller can add its own markers.

use bevy::prelude::*;

mod button;
mod form;
mod level;
mod list;
mod panel;
mod token;
mod tooltip;
mod wheel;

pub use button::*;
pub use form::*;
pub use level::*;
pub use list::*;
pub use panel::*;
pub use token::*;
pub use tooltip::Tooltip;
pub use wheel::*;

pub struct WidgetsPlugin;

impl Plugin for WidgetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<TokenMaterial>::default())
            .add_plugins(UiMaterialPlugin::<WheelMaterial>::default())
            .add_systems(
                Update,
                (
                    button::hover_buttons,
                    list::scroll_lists,
                    tooltip::show_tooltip,
                ),
            );
    }
}

/// Side by side, centered.
pub fn row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
        ..default()
    }
}

/// One under the other.
pub fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        ..default()
    }
}
