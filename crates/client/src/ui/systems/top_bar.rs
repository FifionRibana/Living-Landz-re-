use bevy::{ecs::relationship::RelatedSpawnerCommands, prelude::*};

use crate::ui::{
    components::{ActionMenuMarker, ActionModeMenuButton, ActionModeMenuIcon},
    resources::{ActionModeEnum, UIState},
};

pub fn setup_action_menu(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    asset_server: &Res<AssetServer>,
) {
    let cog_image = asset_server.load("ui/icons/cog.png");
    let village_image = asset_server.load("ui/icons/village.png");

    let sub_tab_normal_image: Handle<Image> =
        asset_server.load("ui/ui_sub_top_bar_button_2_normal.png");
    let sub_tab_hovered_image: Handle<Image> =
        asset_server.load("ui/ui_sub_top_bar_button_2_hovered.png");
    let sub_tab_selected_image: Handle<Image> =
        asset_server.load("ui/ui_sub_top_bar_button_2_selected.png");
    let sub_tab_disabled_image: Handle<Image> =
        asset_server.load("ui/ui_sub_top_bar_button_2_disabled.png");

    let road_image = asset_server.load("ui/icons/stone-path.png");
    let training_image = asset_server.load("ui/icons/graduate-cap.png");
    let diplomacy_image = asset_server.load("ui/icons/shaking-hands.png");

    let sub_menu_images = [
        (road_image, ActionModeEnum::RoadActionMode),
        (village_image, ActionModeEnum::BuildingActionMode),
        (cog_image, ActionModeEnum::ProductionActionMode),
        (training_image, ActionModeEnum::TrainingActionMode),
        (diplomacy_image, ActionModeEnum::DiplomacyActionMode),
    ];

    parent
        .spawn((
            Node {
                width: percent(100),
                height: Val::Px(44.),
                position_type: PositionType::Absolute,
                top: Val::Px(60.),
                left: Val::Px(20.),
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                ..default()
            },
            GlobalZIndex(1001),
            ActionMenuMarker,
            Pickable {
                should_block_lower: true,
                is_hoverable: true,
            },
        ))
        .with_children(|sub_bar_parent| {
            for (index, (sub_menu_image, action_mode)) in sub_menu_images.iter().enumerate() {
                sub_bar_parent
                    .spawn((
                        Button,
                        Node {
                            width: Val::Px(48.),
                            height: Val::Px(44.),
                            margin: UiRect::horizontal(Val::Px(2.)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        ImageNode {
                            image: if index == 0 {
                                sub_tab_selected_image.clone()
                            } else {
                                sub_tab_normal_image.clone()
                            },
                            image_mode: NodeImageMode::Auto,
                            ..default()
                        },
                        ActionModeMenuButton {
                            action_mode: *action_mode,
                        },
                        Pickable {
                            should_block_lower: true,
                            is_hoverable: true,
                        },
                    ))
                    .observe(on_action_button_hovered::<Pointer<Over>>(true))
                    .observe(on_action_button_hovered::<Pointer<Out>>(false))
                    .observe(on_action_menu_button_click)
                    .with_children(|button_parent| {
                        button_parent.spawn((
                            Node {
                                width: Val::Px(28.),
                                height: Val::Px(28.),
                                ..default()
                            },
                            ImageNode {
                                image: sub_menu_image.clone(),
                                image_mode: NodeImageMode::Auto,
                                color: Color::srgb_u8(157, 136, 93),
                                ..default()
                            },
                            ActionModeMenuIcon {
                                action_mode: *action_mode,
                            },
                            Pickable {
                                should_block_lower: false,
                                is_hoverable: false,
                            },
                        ));
                        // Tooltip (hidden by default, shown on hover when disabled)
                        button_parent.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(52.),
                                top: Val::Px(6.),
                                padding: UiRect::axes(Val::Px(8.), Val::Px(4.)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.1, 0.1, 0.1, 0.9)),
                            GlobalZIndex(2000),
                            Visibility::Hidden,
                            crate::ui::components::ActionModeTooltip,
                            Pickable {
                                should_block_lower: false,
                                is_hoverable: false,
                            },
                        ))
                        .with_children(|tt| {
                            tt.spawn((
                                Text::new("Aucune unité compatible"),
                                TextFont {
                                    font_size: 11.,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.9, 0.85, 0.7)),
                                Pickable {
                                    should_block_lower: false,
                                    is_hoverable: false,
                                },
                            ));
                        });
                    });
            }
        });
}

pub fn on_action_button_hovered<E: EntityEvent>(
    state: bool,
) -> impl Fn(On<E>, ResMut<UIState>, Query<&ActionModeMenuButton>) {
    move |event, mut ui_state, action_button_query| {
        if let Ok(action_button) = action_button_query.get(event.event_target()) {
            ui_state.set_action_mode_hovered(action_button.action_mode, state);
        }
    }
}

pub fn on_action_menu_button_click(
    event: On<Pointer<Click>>,
    menu_button_query: Query<(&ActionModeMenuButton, Option<&crate::ui::components::ActionModeDisabled>)>,
    mut ui_state: ResMut<UIState>,
) {
    if let Ok((menu_button, disabled)) = menu_button_query.get(event.entity) {
        if disabled.is_some() {
            // Button is disabled — ignore click
            return;
        }
        if Some(menu_button.action_mode) == ui_state.action_mode {
            info!("Reset action mode");
            ui_state.reset_action_mode();
        } else {
            info!("Set action mode to: {:?}", menu_button.action_mode);
            ui_state.set_action_mode(menu_button.action_mode);
        }
    }
}
