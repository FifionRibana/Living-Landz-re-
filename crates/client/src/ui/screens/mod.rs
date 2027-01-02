//! The parts of the interface laid on the edges of the map, and the wide screens.

use std::collections::HashMap;

use bevy::ecs::system::SystemParam;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;

use shared::goods::Pace;
use shared::grid::{GridCell, GridConfig};

use self::pages::Subject;
use super::fabric::Fabrics;
use super::resources::{CellState, UnitSelectionState};
use super::theme::Theme;
use super::widgets::{TokenMaterial, WheelMaterial};
use crate::camera::MainCamera;
use crate::grid::resources::{FieldBrush, SelectedHexes};
use crate::state::resources::{GameDataCache, WorldCache};
use crate::states::{AppState, GameView, Overlay};

pub mod alerts;
pub mod battle;
pub mod beasts;
pub mod book;
pub mod clock;
pub mod domain;
pub mod events;
pub mod extend;
pub mod facts;
pub mod families;
pub mod field;
pub mod duel;
pub mod fight;
pub mod flock;
pub mod fields;
pub mod frame;
pub mod header;
pub mod map;
pub mod object;
pub mod market;
pub mod lands;
pub mod lords;
pub mod messages;
pub mod orders;
pub mod outlook;
pub mod pages;
pub mod people;
pub mod places;
pub mod person;
pub mod production;
pub mod question;
pub mod region;
pub mod settings;
pub mod sheet;
pub mod time;
pub mod todo;
pub mod troops;
pub mod works;

/// Clicks are read after the map has: a button redrawn by its own click must not let it through.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScreenSet;

pub struct ScreensPlugin;

impl Plugin for ScreensPlugin {
    fn build(&self, app: &mut App) {
        let nav = Nav {
            tabs: [(Group::Tint, settings::DEFAULT_TINT)].into(),
            ..default()
        };
        app.insert_resource(nav)
            .init_resource::<facts::Portraits>()
            .init_resource::<question::Question>()
            .init_resource::<fields::Fields>()
            .init_resource::<fight::Fights>()
            .init_resource::<lords::Lords>()
            .init_resource::<places::Places>()
            .init_resource::<battle::Battles>()
            .init_resource::<battle::Troops>()
            .init_resource::<extend::Expansion>()
            .init_resource::<lands::Known>()
            .configure_sets(
                Update,
                ScreenSet
                    .run_if(in_state(AppState::InGame))
                    .after(crate::grid::input::handlers::handle_map_right_click),
            )
            // It comes with the login, before the first image of the game: unread, it would be lost.
            .add_systems(Update, (extend::receive, lands::receive).before(ScreenSet))
            .add_systems(
                Update,
                (
                    lords::follow,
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
                    (
                        (fields::follow, works::update).chain(),
                        (extend::act, extend::ask, extend::update, extend::paint, extend::tell).chain(),
                        (places::follow, places::draw, places::outline, places::update).chain(),
                        todo::update,
                        time::update,
                        events::update,
                        region::update,
                    ),
                    (
                        people::update,
                        (lands::ask, domain::update).chain(),
                        production::update,
                        market::update,
                        book::update,
                        book::update_search,
                        messages::update,
                        (settings::dye, settings::follow_weather, settings::follow_speed, settings::update).chain(),
                    ),
                    (lords::update, battle::receive, battle::update, battle::paint, lords::place).chain(),
                    question::update,
                    (fight::receive, fight::update, fight::count_down).chain(),
                    alerts::hear,
                    orders::ask_stock,
                    (outlook::receive, outlook::ask),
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
    /// The tab or the item chosen in each group; the first until then.
    tabs: HashMap<Group, usize>,
    /// The page of the encyclopedia; the first one of the category until it is chosen.
    pub entry: Option<Subject>,
    /// Whose family is shown, when it is not the one chosen.
    kin: Option<u64>,
    /// The alerts read, and how many things each was about.
    heard: HashMap<alerts::Worry, usize>,
    /// What is looked for in the encyclopedia.
    pub search: String,
    /// Where the player was before each page they opened, to go back there.
    trail: Vec<Step>,
}

/// What may be asked of the materials: stars, and the quality that is shown so.
pub const LEAST: [(u8, f64); 4] = [(0, 0.0), (2, 35.0), (3, 55.0), (4, 75.0)];

/// A place left for the encyclopedia, or for another of its pages.
#[derive(Clone, PartialEq)]
pub struct Step {
    pub view: GameView,
    /// The one entered.
    pub cell: Option<GridCell>,
    pub category: usize,
    pub entry: Option<Subject>,
}

impl Nav {
    pub fn at(&self, group: Group) -> usize {
        self.tabs.get(&group).copied().unwrap_or(0)
    }

    pub fn draws_streets(&self) -> bool {
        self.at(Group::Works) == works::STREETS
    }

    pub fn paints_fields(&self) -> bool {
        self.at(Group::Works) == works::FIELDS
    }

    pub fn pace(&self) -> Pace {
        self.tabs.get(&Group::Pace).map_or(Pace::Normal, |&i| Pace::ALL[i])
    }

    /// Quality asked of the materials.
    pub fn least(&self) -> f64 {
        LEAST[self.at(Group::Least)].1
    }

    /// Leave the move being asked or the page of the sheet. False when there is neither.
    pub fn step_back(&mut self) -> bool {
        if self.moving {
            self.moving = false;
            return true;
        }
        let before = match self.page {
            sheet::Page::Overview => return false,
            sheet::Page::Building(_) => sheet::Page::Buildings(0),
            sheet::Page::Work(orders::Order::Craft(_)) => sheet::Page::Recipes,
            _ => sheet::Page::Overview,
        };
        self.page = before;
        true
    }

    /// Open the encyclopedia at a page.
    pub fn read(&mut self, subject: Subject, game: &GameDataCache) {
        self.tabs.insert(Group::Book, subject.category(game));
        self.entry = Some(subject);
        self.search.clear();
    }

    /// Remember where the player leaves from, when they go to the encyclopedia. Any other screen
    /// forgets the way.
    fn leave(&mut self, from: Step, to: GameView) {
        if to != GameView::Encyclopedia {
            self.trail.clear();
        } else if from.view != GameView::Encyclopedia {
            self.trail.push(from);
        }
    }

    /// Back to the page or the screen before, if the player came from somewhere.
    pub fn turn_back(&mut self) -> Option<Step> {
        let step = self.trail.pop()?;
        if step.view == GameView::Encyclopedia {
            self.tabs.insert(Group::Book, step.category);
            self.entry = step.entry;
            self.search.clear();
        }
        Some(step)
    }
}

/// Tabs or items of which one is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    People,
    /// In the detail of a person: skills, life, equipment.
    Detail,
    /// Everyone, or the free ones.
    Filter,
    Sort,
    Trade,
    /// The group of people being made.
    Troop,
    /// Where an object is about to be put on, from 1; 0 for nowhere.
    Slot,
    /// Of a work, in the order of `Pace::ALL`.
    Pace,
    /// Asked of the materials: see `LEAST`.
    Least,
    /// A skill of the wheel, from 1; 0 for the one of their trade.
    Skill,
    Domain,
    /// 1 while asking whether to dissolve the domain.
    Dissolve,
    Production,
    /// Reserves by person, or as a list.
    Stores,
    /// The pile shown in the reserves, by its number; the first one for 0.
    Pile,
    Market,
    Book,
    Messages,
    Works,
    Home,
    /// Crops, or orchards.
    PlantKind,
    /// The one being painted: see `fields`.
    Plant,
    Todo,
    Region,
    Event,
    Tint,
    /// Debug: the weather, how strong, and day or night.
    Weather,
    WeatherStrength,
    Night,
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
    /// Whose family is shown: maybe a child, or a dead person.
    Kin(u64),
    /// Choose these people, and them only.
    Crew(Vec<u64>),
    /// Choose them, then where on the map they go.
    March(Vec<u64>),
    /// Where to build a home.
    Homes,
    ClosePeople,
    Page(sheet::Page),
    /// Show a cell on the map.
    Cell(GridCell),
    Enter(GridCell),
    CloseCell,
    /// A pile, in the reserves.
    Pile(u64),
    /// A page of the encyclopedia, from anywhere.
    Read(Subject),
    Tab(Group, usize),
    /// Another page, chosen in the list of the encyclopedia.
    Entry(Subject),
    /// Forget the street or the fields drawn.
    Erase,
}

/// What drawing needs.
#[derive(SystemParam)]
pub struct Kit<'w> {
    pub theme: Res<'w, Theme>,
    pub fabrics: Res<'w, Fabrics>,
    pub tokens: ResMut<'w, Assets<TokenMaterial>>,
    pub wheels: ResMut<'w, Assets<WheelMaterial>>,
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
    game: Res<GameDataCache>,
    grid: Res<GridConfig>,
    view: Res<State<GameView>>,
    book: Query<&Drawn<book::Book>>,
    mut nav: ResMut<Nav>,
    mut next_view: ResMut<NextState<GameView>>,
    mut next_overlay: ResMut<NextState<Overlay>>,
    mut chosen: ResMut<UnitSelectionState>,
    mut selected: ResMut<SelectedHexes>,
    mut inside: ResMut<CellState>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
    mut brush: ResMut<FieldBrush>,
) {
    // Touching a cell of the map opens its sheet again.
    if selected.is_changed() && !selected.ids.is_empty() && nav.closed {
        nav.closed = false;
    }
    for (interaction, go) in &clicked {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let here = Step {
            view: *view.get(),
            cell: inside.cell(),
            category: nav.at(Group::Book),
            entry: shown(&book),
        };
        let mut open = |nav: &mut Nav, to| {
            nav.leave(here.clone(), to);
            next_overlay.set(Overlay::None);
            next_view.set(to);
        };
        match go {
            Go::Screen(to) => open(&mut nav, *to),
            Go::Side(side) if side == overlay.get() => next_overlay.set(Overlay::None),
            Go::Side(side) => next_overlay.set(*side),
            Go::Reduce => nav.reduced = !nav.reduced,
            Go::Values => nav.values = !nav.values,
            Go::Sort => nav.by_free = !nav.by_free,
            Go::Move => nav.moving = !nav.moving,
            Go::Everyone => open(&mut nav, GameView::People),
            Go::Kin(id) => nav.kin = Some(*id),
            Go::Person(id) => {
                nav.kin = None;
                nav.tabs.remove(&Group::Slot);
                if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
                    chosen.toggle(*id);
                } else if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                    chosen.add(*id);
                } else {
                    chosen.select(*id);
                }
            }
            Go::Detail(id) => {
                nav.kin = None;
                chosen.select(*id);
                open(&mut nav, GameView::People);
            }
            Go::Crew(ids) => chosen.select_multiple(ids),
            Go::March(ids) => {
                chosen.select_multiple(ids);
                open(&mut nav, GameView::Map);
                nav.moving = true;
            }
            Go::Homes => {
                nav.tabs.insert(Group::Works, works::HOMES_TAB);
                next_view.set(GameView::Map);
                next_overlay.set(Overlay::Works);
            }
            Go::ClosePeople => {
                chosen.clear();
                nav.moving = false;
            }
            Go::Page(page) => nav.page = *page,
            Go::Cell(cell) => {
                open(&mut nav, GameView::Map);
                selected.clear();
                selected.add(cell.to_hex());
                nav.closed = false;
                let center = grid.layout.hex_to_world_pos(cell.to_hex());
                camera.translation = center.extend(camera.translation.z);
            }
            Go::Pile(id) => {
                nav.tabs.insert(Group::Production, production::RESERVES);
                nav.tabs.insert(Group::Pile, *id as usize);
                open(&mut nav, GameView::Production);
            }
            Go::Enter(cell) => {
                inside.enter_view(
                    world.get_cell(cell).cloned(),
                    world.building_in_use(cell).cloned(),
                );
                open(&mut nav, GameView::Cell);
            }
            Go::CloseCell => {
                nav.closed = true;
                nav.page = default();
            }
            Go::Read(subject) => {
                if here.view == GameView::Encyclopedia {
                    nav.trail.push(here);
                } else {
                    open(&mut nav, GameView::Encyclopedia);
                }
                nav.read(*subject, &game);
            }
            Go::Tab(group, i) => {
                nav.tabs.insert(*group, *i);
                if *group == Group::Book {
                    nav.entry = None;
                    nav.search.clear();
                }
            }
            Go::Entry(subject) => nav.entry = Some(*subject),
            Go::Erase => {
                selected.clear();
                brush.cells.clear();
            }
        }
    }
}

/// The page on screen.
fn shown(book: &Query<&Drawn<book::Book>>) -> Option<Subject> {
    let page = book.single().ok()?.0.page.as_ref()?;
    Some(page.subject)
}

/// What the player looks at, besides the names under the cursor.
fn looked_at(
    view: GameView,
    nav: &Nav,
    facts: &facts::Facts,
    chosen: &UnitSelectionState,
    cell: Option<GridCell>,
) -> Option<Subject> {
    let person = chosen.primary().and_then(|id| facts.person(id));
    match view {
        GameView::People => {
            let person = person.or_else(|| facts.people().into_iter().next())?;
            people::subject(nav, facts, &person)
        }
        GameView::Domain => {
            let domain = facts.player.organization.as_ref()?;
            Some(Subject::Organization(domain.organization_type))
        }
        GameView::Map | GameView::Cell => {
            let cell = cell.filter(|_| !nav.closed);
            let building = cell.and_then(|cell| facts.building(&cell));
            let land = || Some(facts.world.get_cell(&cell?)?.biome);
            cell.and_then(|_| sheet::subject(nav.page, facts))
                .or(person.map(|person| Subject::Job(person.job)))
                .or(building.map(Subject::Building))
                .or_else(|| land().map(Subject::Land))
        }
        _ => None,
    }
}

/// The keys 1 to 7 open the screens, whatever the layout of the keyboard. F1 opens the
/// encyclopedia at what is being looked at.
fn shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    facts: facts::Facts,
    names: Query<(&Interaction, &Go)>,
    view: Res<State<GameView>>,
    book: Query<&Drawn<book::Book>>,
    chosen: Res<UnitSelectionState>,
    selected: Res<SelectedHexes>,
    inside: Res<CellState>,
    mut nav: ResMut<Nav>,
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
    let here = Step {
        view: *view.get(),
        cell: inside.cell(),
        category: nav.at(Group::Book),
        entry: shown(&book),
    };
    if keys.just_pressed(KeyCode::F1) {
        let cell = here.cell.or(selected.ids.last().map(GridCell::from_hex));
        let pointed = names.iter().find_map(|(interaction, go)| match go {
            Go::Read(subject) if *interaction == Interaction::Hovered => Some(*subject),
            _ => None,
        });
        let subject = pointed.or_else(|| looked_at(here.view, &nav, &facts, &chosen, cell));
        if here.view != GameView::Encyclopedia {
            nav.leave(here.clone(), GameView::Encyclopedia);
            next_view.set(GameView::Encyclopedia);
        } else if subject.is_some() {
            nav.trail.push(here.clone());
        }
        if let Some(subject) = subject {
            nav.read(subject, &facts.game);
        }
        next_overlay.set(Overlay::None);
    }
    if focus.0.is_some() {
        return;
    }
    if let Some(i) = DIGITS.iter().position(|key| keys.just_pressed(*key)) {
        nav.leave(here, GameView::SCREENS[i]);
        next_overlay.set(Overlay::None);
        next_view.set(GameView::SCREENS[i]);
    }
}
