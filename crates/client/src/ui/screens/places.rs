//! Where what the player is about to put may stand: its cells in green on the map, and why not
//! under the cursor. The rule is the one of the server.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use shared::farming::starting_fertility;
use shared::grid::{GridCell, GridConfig};
use shared::land::{NoRoom, choose};
use shared::territory::{Rank, Refusal, Wanted, place};
use shared::{BuildingTypeEnum, StreetData};

use super::facts::{Facts, Ground};
use super::lords::Over;
use super::sheet::{HOMES, Page};
use super::{Drawn, Group, Kit, Nav, Region, show};
use crate::camera::MainCamera;
use crate::grid::input::handlers::OverUi;
use crate::grid::resources::{FieldBrush, RoadPreview, SelectedHexes};
use crate::grid::systems::Layer;
use crate::networking::client::game_client::world_name;
use crate::states::{AppState, GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme;

/// No rank is asked for until domains can rise, as on the server.
const ANY_RANK: Rank = Rank::City;
/// Under the cells being painted, over what stands on the ground.
const Z: f32 = 0.14;
const CAN: Color = Color::srgb(0.45, 0.85, 0.5);
const CANNOT: Color = Color::srgb(0.91, 0.33, 0.28);
const WIDTH: f32 = 260.0;

#[derive(Resource, Default, PartialEq)]
pub struct Places {
    wanted: Option<Wanted>,
    pub can: Vec<GridCell>,
    /// The cell under the cursor that is refused, and why.
    pub under: Option<(GridCell, String)>,
}

/// Whether the land and the room between the streets let something stand on a cell, or why not.
pub fn verdict(facts: &Facts, ground: &Ground, grid: &GridConfig, cell: &GridCell, wanted: Wanted) -> Result<(), String> {
    let answer = place(cell, wanted, ANY_RANK, &|cell| ground.at(cell));
    answer.map_err(|why| why.phrase(facts.domain.other(cell)))?;
    let Wanted::Building(kind) = wanted else { return Ok(()) };
    match room(facts, grid, cell, kind) {
        Some(NoRoom::Streets) => Err(Key::NoRoomHere.into()),
        Some(NoRoom::Water) => Err(Refusal::Water.phrase("")),
        None => Ok(()),
    }
}

fn room(facts: &Facts, grid: &GridConfig, cell: &GridCell, kind: BuildingTypeEnum) -> Option<NoRoom> {
    let chunk = cell.to_chunk_id(&grid.layout);
    let terrain = facts.world.get_terrain(&world_name(), &chunk)?;
    choose(&grid.layout, cell, kind, facts.world.streets_for_chunk(&chunk), &terrain.sdf_data).err()
}

/// What the player is choosing a place for.
fn wanted(facts: &Facts, nav: &Nav, view: &GameView, overlay: &Overlay, brush: &FieldBrush, road: &RoadPreview) -> Option<Wanted> {
    if *view != GameView::Map {
        return None;
    }
    match overlay {
        // A street already drawn says by itself whether it may be built.
        Overlay::Works if nav.draws_streets() => (road.path.len() < 2).then_some(Wanted::Street),
        Overlay::Works if nav.paints_fields() => {
            matches!(brush.tool, Some(crate::grid::resources::Tool::Plant(_))).then_some(Wanted::Field)
        }
        Overlay::Works if nav.at(Group::Works) == super::works::HOMES_TAB => {
            facts.game.buildable(HOMES).nth(nav.at(Group::Home)).map(Wanted::Building)
        }
        Overlay::None if !nav.closed => match nav.page {
            Page::Building(kind) => Some(Wanted::Building(kind)),
            _ => None,
        },
        _ => None,
    }
}

/// The room between the streets is long to look for: once for each cell, until its streets change.
#[derive(Default)]
pub(super) struct Tried {
    kind: Option<BuildingTypeEnum>,
    cells: HashMap<GridCell, (Vec<StreetData>, bool)>,
}

pub(super) fn follow(
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    grid: Res<GridConfig>,
    brush: Res<FieldBrush>,
    road: Res<RoadPreview>,
    selected: Res<SelectedHexes>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    over_ui: OverUi,
    mut tried: Local<Tried>,
    mut places: ResMut<Places>,
) {
    let wanted = wanted(&facts, &nav, view.get(), overlay.get(), &brush, &road);
    // A building that grows stays where it is.
    let chosen = selected.ids.last().map(GridCell::from_hex);
    let grows = *overlay.get() == Overlay::None && chosen.is_some_and(|cell| facts.world.get_building(&cell).is_some());
    let Some(wanted) = wanted.filter(|_| !grows) else {
        places.set_if_neq(default());
        return;
    };
    let ground = facts.ground();
    if places.wanted != Some(wanted) || facts.changed() {
        let all: HashSet<GridCell> = match wanted {
            Wanted::Street => ground.beside_streets(),
            _ => facts.domain.ours.clone(),
        };
        let kind = match wanted {
            Wanted::Building(kind) => Some(kind),
            _ => None,
        };
        if tried.kind != kind {
            *tried = Tried { kind, cells: default() };
        }
        let mut fits = |cell: &GridCell| {
            let Some(kind) = kind else { return true };
            let streets = facts.world.streets_for_chunk(&cell.to_chunk_id(&grid.layout));
            match tried.cells.get(cell) {
                Some((among, fits)) if among == streets => *fits,
                _ => {
                    let fits = room(&facts, &grid, cell, kind).is_none();
                    tried.cells.insert(*cell, (streets.to_vec(), fits));
                    fits
                }
            }
        };
        let grows_there = |cell: &GridCell| {
            wanted != Wanted::Field || ground.at(cell).is_some_and(|land| starting_fertility(land.biome).is_some())
        };
        let may = |cell: &GridCell| place(cell, wanted, ANY_RANK, &|cell| ground.at(cell)).is_ok() && grows_there(cell);
        let mut can: Vec<_> = all.into_iter().filter(|cell| may(cell) && fits(cell)).collect();
        can.sort_by_key(|cell| (cell.q, cell.r));
        if (places.wanted, &places.can) != (Some(wanted), &can) {
            (places.wanted, places.can) = (Some(wanted), can);
        }
    }
    let pointed = window.cursor_position().filter(|_| !over_ui.get());
    let pointed = pointed.and_then(|at| camera.0.viewport_to_world_2d(camera.1, at).ok());
    let pointed = pointed.map(|at| GridCell::from_hex(&grid.layout.world_pos_to_hex(at)));
    // The brush says why by itself.
    let pointed = pointed.filter(|cell| !places.can.contains(cell) && !brush.cells.contains(cell));
    if places.under.as_ref().map(|(cell, _)| *cell) != pointed || facts.changed() {
        let why = |cell: GridCell| Some((cell, verdict(&facts, &ground, &grid, &cell, wanted).err()?));
        let under = pointed.and_then(why);
        if places.under != under {
            places.under = under;
        }
    }
}

#[derive(Component)]
pub(super) struct Green;

pub(super) fn draw(
    mut commands: Commands,
    places: Res<Places>,
    grid: Res<GridConfig>,
    old: Query<Entity, With<Green>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut last: Local<Vec<GridCell>>,
) {
    if *last == places.can {
        return;
    }
    last.clone_from(&places.can);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let cells = places.can.iter().map(|cell| (*cell, CAN.with_alpha(0.4))).collect();
    if let Some(Layer { mesh, at }) = Layer::new(&grid, cells, Z) {
        commands.spawn((
            Green,
            Mesh2d(meshes.add(mesh)),
            MeshMaterial2d(materials.add(Layer::material())),
            Transform::from_translation(at),
            DespawnOnExit(AppState::InGame),
        ));
    }
}

pub(super) fn outline(places: Res<Places>, grid: Res<GridConfig>, mut gizmos: Gizmos) {
    let mut around = |cell: &GridCell, color: Color, size: f32| {
        let center = grid.layout.hex_to_world_pos(cell.to_hex());
        let corners = grid.layout.hex_corners(cell.to_hex()).map(|corner| center + (corner - center) * size);
        gizmos.linestrip_2d(corners.into_iter().chain([corners[0]]), color);
    };
    for cell in &places.can {
        around(cell, CAN.lighter(0.15), 0.97);
    }
    if let Some((cell, _)) = &places.under {
        for size in [0.97, 0.94, 0.91] {
            around(cell, CANNOT, size);
        }
    }
}

/// Why not, above the cell.
#[derive(PartialEq)]
pub struct Why(pub GridCell, pub String);

pub(super) fn update(mut commands: Commands, mut kit: Kit, drawn: Query<(Entity, &Drawn<Why>)>, places: Res<Places>) {
    let why = places.under.clone().map(|(cell, why)| Why(cell, why));
    show(&mut commands, &mut kit, &drawn, why);
}

impl Region for Why {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let node = Node {
            position_type: PositionType::Absolute,
            width: px(WIDTH),
            justify_content: JustifyContent::Center,
            display: Display::None,
            ..default()
        };
        let over = Over(self.0, vec2(-WIDTH / 2.0, -50.0));
        p.spawn((node, over, GlobalZIndex(-1), Pickable::IGNORE)).with_children(|p| {
            p.spawn((
                Node { padding: UiRect::axes(px(8), px(3)), ..default() },
                BackgroundColor(Color::srgba(0.42, 0.1, 0.08, 0.92)),
                Pickable::IGNORE,
                children![kit.theme.bold(self.1.clone(), 15.0, theme::TEXT)],
            ));
        });
    }
}
