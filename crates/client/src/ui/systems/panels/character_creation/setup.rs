use bevy::prelude::*;

use super::components::*;
use super::resources::{CharacterCreationState, Gender};
use crate::states::AppState;
use crate::ui::screens::Kit;
use crate::ui::systems::panels::page::{back_or_validate, layer, page, preview, root};
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

pub fn setup_character_creation(
    mut commands: Commands,
    mut kit: Kit,
    state: Res<CharacterCreationState>,
) {
    commands
        .spawn(root(AppState::CharacterCreation))
        .with_children(|p| character(p, &mut kit, &state));
}

pub fn character(p: &mut ChildSpawnerCommands, kit: &mut Kit, state: &CharacterCreationState) {
    page(p, kit, 800.0, |p, kit| {
        let theme = &kit.theme;
        p.spawn(theme.title(Key::Character, theme::BIG_TITLE));
        p.spawn(Node {
            column_gap: px(24),
            ..default()
        })
        .with_children(|p| {
            p.spawn(column(theme::GAP)).with_children(|p| {
                preview(p).with_children(|p| {
                    for chosen in &state.layers {
                        let mark = LayerPreviewImage {
                            category: chosen.category,
                        };
                        p.spawn((layer(theme.image(&chosen.asset_path())), mark));
                    }
                });
                field(p, theme, Key::FirstName, FirstNameInput);
                p.spawn(row(0.0)).with_children(|p| {
                    let (look, word) = (ButtonLook::Quiet, Key::Random.fr());
                    button(p, theme, look, Some("boucle"), word, 1.0).insert(RandomNameButton);
                });
            });
            p.spawn(Node {
                flex_grow: 1.0,
                ..column(theme::GAP)
            })
            .with_children(|p| {
                p.spawn(theme.text(Key::Look, theme::MUTED));
                p.spawn(row(0.0)).with_children(|p| {
                    for gender in [Gender::Male, Gender::Female] {
                        let look = if gender == state.gender {
                            ButtonLook::Active
                        } else {
                            ButtonLook::Quiet
                        };
                        button(p, theme, look, None, gender.label().fr(), 1.0)
                            .insert(GenderButton { gender });
                    }
                });
                for layer in &state.layers {
                    let category = layer.category;
                    let arrow = |direction| LayerArrowButton {
                        category,
                        direction,
                    };
                    let marks = (
                        arrow(ArrowDirection::Prev),
                        LayerCounterText { category },
                        arrow(ArrowDirection::Next),
                    );
                    let (name, value) = (category.label(), layer.counter_text());
                    chooser(p, theme, category.icon(), name, value, marks);
                }
                p.spawn(row(0.0)).with_children(|p| {
                    let (look, word) = (ButtonLook::Quiet, Key::Random.fr());
                    button(p, theme, look, Some("boucle"), word, 1.0).insert(RandomAllButton);
                });
                p.spawn(theme.text(Key::WearLater, theme::MUTED));
            });
        });
        back_or_validate(p, kit, BackToLoginButton, ValidateButton);
    });
}
