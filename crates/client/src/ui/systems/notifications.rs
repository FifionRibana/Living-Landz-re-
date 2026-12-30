use bevy::prelude::*;

use crate::state::resources::{NotificationKind, NotificationState};
use crate::states::AppState;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::row;

/// The messages stand one above the other, in the middle of the bottom.
#[derive(Component)]
pub struct NotificationContainer;

#[derive(Component)]
pub struct ToastNotification(Timer);

const TOAST_SECONDS: f32 = 4.0;

pub fn setup_notification_container(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            bottom: px(20),
            width: percent(100),
            flex_direction: FlexDirection::ColumnReverse,
            align_items: AlignItems::Center,
            row_gap: px(8),
            ..default()
        },
        GlobalZIndex(2000),
        Pickable::IGNORE,
        NotificationContainer,
        DespawnOnExit(AppState::InGame),
    ));
}

pub fn spawn_notifications(
    mut commands: Commands,
    mut state: ResMut<NotificationState>,
    theme: Res<Theme>,
    container: Single<Entity, With<NotificationContainer>>,
) {
    if state.queue.is_empty() {
        return;
    }
    while let Some(next) = state.next() {
        let (icon, color) = match next.kind {
            NotificationKind::Error => ("alerte", theme::BAD),
            NotificationKind::Success => ("ok", theme::GOOD),
            NotificationKind::Info => ("cloche", Color::WHITE),
        };
        commands.entity(*container).with_child((
            ToastNotification(Timer::from_seconds(TOAST_SECONDS, TimerMode::Once)),
            Node {
                max_width: px(450),
                padding: UiRect::axes(px(14), px(9)),
                border_radius: BorderRadius::all(px(theme::RADIUS)),
                ..row(10.0)
            },
            BackgroundColor(theme::SOLID),
            children![
                theme.icon(icon, 18.0, color),
                theme.text(next.message, Color::WHITE)
            ],
        ));
    }
}

pub fn despawn_notifications(
    mut commands: Commands,
    time: Res<Time>,
    mut toasts: Query<(Entity, &mut ToastNotification)>,
) {
    for (entity, mut toast) in &mut toasts {
        if toast.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}
