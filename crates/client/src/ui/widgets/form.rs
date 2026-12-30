use bevy::prelude::*;
use bevy_ui_text_input::{TextInputMode, TextInputNode, TextInputPrompt};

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
