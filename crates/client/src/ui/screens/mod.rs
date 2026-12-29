//! The parts of the interface laid on the edges of the map, and the wide screens.

use bevy::ecs::system::SystemParam;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;

use shared::ProfessionEnum;
use shared::grid::{GridCell, GridConfig};

use super::fabric::Fabrics;
use super::resources::{CellState, UnitSelectionState};
use super::theme::Theme;
use super::widgets::TokenMaterial;
use crate::camera::MainCamera;
use crate::grid::resources::SelectedHexes;
use crate::state::resources::WorldCache;
use crate::states::{AppState, GameView, Overlay};

mod clock;
mod facts;
mod header;
mod map;
mod orders;
mod person;
mod sheet;

/// Clicks are read after the map has: a button redrawn by its own click must not let it through.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScreenSet;

pub struct ScreensPlugin;

impl Plugin for ScreensPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Nav>()
            .init_resource::<facts::Portraits>()
            .configure_sets(
                Update,
                ScreenSet
                    .run_if(in_state(AppState::InGame))
                    .after(crate::grid::input::handlers::handle_map_right_click),
            )
            .add_systems(
                Update,
                (
                    (shortcuts, orders::send_people, follow_clicks, orders::send),
                    facts::paint_portraits,
                    (
                        header::update,
                        map::update_buttons,
                        map::update_people,
                        sheet::update,
                        sheet::follow_cell,
                        person::update,
                    ),
                )
                    .chain()
                    .in_set(ScreenSet),
            );
    }
}

/// What the player chose to see, beyond `GameView` and `Overlay`.
#[derive(Resource, Default, Clone, PartialEq)]
pub struct Nav {
    pub reduced: bool,
    /// The eye: every value on the map.
    pub values: bool,
    /// The free people first, rather than the nearest.
    pub by_free: bool,
    /// The next cell touched is where the chosen people go.
    pub moving: bool,
    pub page: sheet::Page,
    /// The sheet of the cell was closed; choosing a cell opens it again.
    pub closed: bool,
}

/// Where a click leads. Nothing here reaches the server.
#[derive(Component, Clone, PartialEq)]
pub enum Go {
    Screen(GameView),
    /// Open it, or close it if it is open.
    Side(Overlay),
    Reduce,
    Values,
    Sort,
    /// Choose where the chosen people go, or give it up.
    Move,
    Everyone,
    /// Choose someone; with Ctrl or Shift, along with the others.
    Person(u64),
    Detail(u64),
    ClosePeople,
    Page(sheet::Page),
    /// Show a cell on the map.
    Cell(GridCell),
    Enter(GridCell),
    CloseCell,
    Job(ProfessionEnum),
}

/// What drawing needs.
#[derive(SystemParam)]
pub struct Kit<'w> {
    pub theme: Res<'w, Theme>,
    pub fabrics: Res<'w, Fabrics>,
    pub tokens: ResMut<'w, Assets<TokenMaterial>>,
}

/// A part of the screen, drawn again when what it shows changes.
pub trait Region: PartialEq + Send + Sync + 'static {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit);
}

#[derive(Component)]
pub struct Drawn<R>(pub R);

pub fn show<R: Region>(
    commands: &mut Commands,
    kit: &mut Kit,
    drawn: &Query<(Entity, &Drawn<R>)>,
    wanted: Option<R>,
) {
    if drawn.single().ok().map(|(_, old)| &old.0) == wanted.as_ref() {
        return;
    }
    for (entity, _) in drawn {
        commands.entity(entity).despawn();
    }
    if let Some(region) = wanted {
        let mut root = commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            Pickable::IGNORE,
            DespawnOnExit(AppState::InGame),
        ));
        root.with_children(|p| region.draw(p, kit));
        root.insert(Drawn(region));
    }
}

/// A node at `left`, `top`.
pub fn at(left: f32, top: f32, node: Node) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        ..node
    }
}

fn follow_clicks(
    clicked: Query<(&Interaction, &Go), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    overlay: Res<State<Overlay>>,
    world: Res<WorldCache>,
    grid: Res<GridConfig>,
    mut nav: ResMut<Nav>,
    mut next_view: ResMut<NextState<GameView>>,
    mut next_overlay: ResMut<NextState<Overlay>>,
    mut chosen: ResMut<UnitSelectionState>,
    mut selected: ResMut<SelectedHexes>,
    mut inside: ResMut<CellState>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
) {
    // Touching a cell of the map opens its sheet again.
    if selected.is_changed() && !selected.ids.is_empty() && nav.closed {
        nav.closed = false;
    }
    for (interaction, go) in &clicked {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let mut open = |view| {
            next_overlay.set(Overlay::None);
            next_view.set(view);
        };
        match go {
            Go::Screen(view) => open(*view),
            Go::Side(side) if side == overlay.get() => next_overlay.set(Overlay::None),
            Go::Side(side) => next_overlay.set(*side),
            Go::Reduce => nav.reduced = !nav.reduced,
            Go::Values => nav.values = !nav.values,
            Go::Sort => nav.by_free = !nav.by_free,
            Go::Move => nav.moving = !nav.moving,
            Go::Everyone => open(GameView::People),
            Go::Person(id) => {
                if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
                    chosen.toggle(*id);
                } else if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                    chosen.add(*id);
                } else {
                    chosen.select(*id);
                }
            }
            Go::Detail(id) => {
                chosen.select(*id);
                open(GameView::People);
            }
            Go::ClosePeople => {
                chosen.clear();
                nav.moving = false;
            }
            Go::Page(page) => nav.page = *page,
            Go::Cell(cell) => {
                open(GameView::Map);
                selected.clear();
                selected.add(cell.to_hex());
                nav.closed = false;
                let center = grid.layout.hex_to_world_pos(cell.to_hex());
                camera.translation = center.extend(camera.translation.z);
            }
            Go::Enter(cell) => {
                inside.enter_view(
                    world.get_cell(cell).cloned(),
                    world.get_building(cell).cloned(),
                );
                open(GameView::Cell);
            }
            Go::CloseCell => nav.closed = true,
            Go::Job(_) => open(GameView::Encyclopedia),
        }
    }
}

/// The keys 1 to 7 open the screens, whatever the layout of the keyboard.
fn shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    mut next_view: ResMut<NextState<GameView>>,
    mut next_overlay: ResMut<NextState<Overlay>>,
) {
    const DIGITS: [KeyCode; 7] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
    ];
    if focus.0.is_some() {
        return;
    }
    if let Some(i) = DIGITS.iter().position(|key| keys.just_pressed(*key)) {
        next_overlay.set(Overlay::None);
        next_view.set(GameView::SCREENS[i]);
    }
}
