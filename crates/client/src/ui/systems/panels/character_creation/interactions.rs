use bevy::prelude::*;
use bevy_ui_text_input::{
    TextInputBuffer, TextInputQueue, actions::TextInputAction, actions::TextInputEdit,
};

use crate::networking::client::game_client::SendCreateLord;
use crate::state::resources::ConnectionStatus;
use crate::states::AppState;
use crate::ui::theme::Theme;
use crate::ui::widgets::{ButtonLook, Hover};

use super::components::*;
use super::resources::CharacterCreationState;

// ─── Arrow button clicks ────────────────────────────────────────────────────

pub fn handle_arrow_clicks(
    query: Query<(&Interaction, &LayerArrowButton), Changed<Interaction>>,
    mut creation_state: ResMut<CharacterCreationState>,
) {
    for (interaction, arrow) in query.iter() {
        if *interaction != Interaction::Pressed {
            continue;
        }

        if let Some(layer) = creation_state.layer_mut(arrow.category) {
            match arrow.direction {
                ArrowDirection::Prev => layer.prev(),
                ArrowDirection::Next => layer.next(),
            }
            info!(
                "Layer {:?} changed to {} / {}",
                arrow.category,
                layer.current + 1,
                layer.total
            );
        }
    }
}

// ─── Gender buttons ─────────────────────────────────────────────────────────

pub fn handle_gender_click(
    query: Query<(&Interaction, &GenderButton), Changed<Interaction>>,
    mut creation_state: ResMut<CharacterCreationState>,
) {
    for (interaction, btn) in query.iter() {
        if *interaction == Interaction::Pressed {
            info!("Gender set to {:?}", btn.gender);
            creation_state.set_gender(btn.gender);
        }
    }
}

/// The chosen gender looks like a chosen tab.
pub fn update_gender_visuals(
    creation_state: Res<CharacterCreationState>,
    theme: Res<Theme>,
    mut buttons: Query<(
        &GenderButton,
        &mut Hover,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    mut words: Query<&mut TextColor>,
) {
    if !creation_state.is_changed() {
        return;
    }
    for (button, mut hover, mut color, mut edge, children) in &mut buttons {
        let look = if button.gender == creation_state.gender {
            ButtonLook::Active
        } else {
            ButtonLook::Quiet
        };
        let (rest, over, border, ink) = look.colors(&theme);
        *hover = Hover(rest, over);
        color.0 = rest;
        *edge = BorderColor::all(border);
        if let Ok(mut word) = words.get_mut(children[0]) {
            word.0 = ink;
        }
    }
}

// ─── Random all button ──────────────────────────────────────────────────────

pub fn handle_random_all_click(
    query: Query<&Interaction, (Changed<Interaction>, With<RandomAllButton>)>,
    mut creation_state: ResMut<CharacterCreationState>,
) {
    for interaction in query.iter() {
        if *interaction == Interaction::Pressed {
            info!("Randomizing all");
            creation_state.randomize_all();
        }
    }
}

// ─── Random name button ─────────────────────────────────────────────────────

pub fn handle_random_name_click(
    query: Query<&Interaction, (Changed<Interaction>, With<RandomNameButton>)>,
    mut creation_state: ResMut<CharacterCreationState>,
) {
    for interaction in query.iter() {
        if *interaction == Interaction::Pressed {
            info!("Randomizing name");
            creation_state.randomize_name();
        }
    }
}

// ─── Back button ────────────────────────────────────────────────────────────

pub fn handle_back_click(
    query: Query<&Interaction, (Changed<Interaction>, With<BackToLoginButton>)>,
    mut connection: ResMut<ConnectionStatus>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    for interaction in query.iter() {
        if *interaction == Interaction::Pressed {
            info!("Back to login from character creation");
            connection.reset_auth();
            next_state.set(AppState::Login);
        }
    }
}

// ─── Validate button ────────────────────────────────────────────────────────

pub fn handle_validate_click(
    query: Query<&Interaction, (Changed<Interaction>, With<ValidateButton>)>,
    creation_state: Res<CharacterCreationState>,
    mut create_lord_events: MessageWriter<SendCreateLord>,
) {
    for interaction in query.iter() {
        if *interaction != Interaction::Pressed {
            continue;
        }

        let first_name = creation_state.first_name.trim();
        if first_name.is_empty() {
            warn!("Cannot create lord: first name is empty");
            return;
        }

        let portrait_layers = creation_state
            .layers
            .iter()
            .map(|l| l.current.to_string())
            .collect::<Vec<_>>()
            .join(",");

        let gender = match creation_state.gender {
            super::resources::Gender::Male => "male",
            super::resources::Gender::Female => "female",
        };

        create_lord_events.write(SendCreateLord {
            first_name: first_name.to_string(),
            gender: gender.to_string(),
            portrait_layers,
        });
        info!("CreateLord sent via lightyear");
    }
}

// ─── Sync name: resource ↔ TextInput ────────────────────────────────────────

/// Read TextInput → update resource (when user types manually).
/// Only runs when there's no pending programmatic push.
pub fn sync_name_input(
    query: Query<&TextInputBuffer, With<FirstNameInput>>,
    mut creation_state: ResMut<CharacterCreationState>,
) {
    // Don't sync while a programmatic push is pending (would overwrite it)
    if creation_state.pending_name_push.is_some() {
        return;
    }

    for buffer in query.iter() {
        let text = buffer.get_text().to_string();
        if text != creation_state.first_name {
            creation_state.first_name = text;
        }
    }
}

/// Push programmatic name changes → TextInput buffer.
/// Consumes `pending_name_push` to avoid feedback loops.
pub fn push_name_to_input(
    mut creation_state: ResMut<CharacterCreationState>,
    mut query: Query<(&TextInputBuffer, &mut TextInputQueue), With<FirstNameInput>>,
) {
    // Taking it marks the state as changed: look first.
    if creation_state.pending_name_push.is_none() {
        return;
    }
    let Some(new_name) = creation_state.pending_name_push.take() else {
        return;
    };

    for (typed, mut queue) in query.iter_mut() {
        // Selecting all panics on an empty field: erase on both sides of the cursor.
        for _ in typed.get_text().chars() {
            queue.add(TextInputAction::Edit(TextInputEdit::Backspace));
            queue.add(TextInputAction::Edit(TextInputEdit::Delete));
        }
        queue.add(TextInputAction::Edit(TextInputEdit::Paste(
            new_name.clone(),
        )));
    }
}
