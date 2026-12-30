use bevy::prelude::*;

use super::components::*;
use super::resources::CoatOfArmsCreationState;
use crate::states::AppState;
use crate::ui::screens::Kit;
use crate::ui::systems::panels::page::{back_or_validate, layer, page, preview, root};
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

pub fn setup_coat_of_arms_creation(
    mut commands: Commands,
    mut kit: Kit,
    state: Res<CoatOfArmsCreationState>,
) {
    commands
        .spawn(root(AppState::CoatOfArmsCreation))
        .with_children(|p| coat_of_arms(p, &mut kit, &state));
}

pub fn coat_of_arms(p: &mut ChildSpawnerCommands, kit: &mut Kit, state: &CoatOfArmsCreationState) {
    page(p, kit, 800.0, |p, kit| {
        let theme = &kit.theme;
        let chosen = || state.layers.iter().filter(|l| l.layer.is_available());
        p.spawn(theme.title(Key::CoatOfArms, theme::BIG_TITLE));
        p.spawn(Node {
            column_gap: px(24),
            ..default()
        })
        .with_children(|p| {
            p.spawn(column(theme::GAP)).with_children(|p| {
                preview(p).with_children(|p| {
                    for chosen in chosen() {
                        let mark = HeraldryPreviewImage {
                            layer: chosen.layer,
                        };
                        p.spawn((layer(theme.image(&chosen.asset_path())), mark));
                    }
                });
                field(p, theme, Key::Motto, MottoInput);
            });
            p.spawn(Node {
                flex_grow: 1.0,
                ..column(theme::GAP)
            })
            .with_children(|p| {
                for chosen in chosen() {
                    let layer = chosen.layer;
                    let arrow = |direction| HeraldryArrowButton { layer, direction };
                    let marks = (
                        arrow(HeraldryArrowDirection::Prev),
                        HeraldryCounterText { layer },
                        arrow(HeraldryArrowDirection::Next),
                    );
                    let (name, value) = (layer.label(), chosen.counter_text());
                    chooser(p, theme, layer.icon(), name, value, marks);
                }
                p.spawn(theme.text(Key::BordureLater, theme::MUTED));
            });
        });
        back_or_validate(p, kit, CoaBackButton, CoaValidateButton);
    });
}
