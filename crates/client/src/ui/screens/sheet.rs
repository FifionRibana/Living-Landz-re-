//! The sheet of a cell or of its building: identity, state, content, then one main action.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use hexx::HexLayout;
use shared::farming::Field;
use shared::goods::{Pace, building_level, stars};
use shared::grid::{GridCell, GridConfig};
use shared::kit::{BUILDINGS, Manner};
use shared::land::{NoRoom, choose};
use shared::protocol::people::Outcome;
use shared::territory::{Rank, Refusal, Wanted, Way, lost_on_the_way, place, rank_for, way};
use shared::wildlife::HUNT_LUCK;
use shared::{
    BiomeTypeEnum, BuildingCategoryEnum, BuildingTypeEnum, ResourceSpecificTypeEnum, ShoreType, StreetData,
};

use super::alerts::alone_percent;
use super::facts::{Facts, Task, now};
use super::beasts::{self, Sign};
use super::field::{self, FieldSheet};
use super::flock::{self, FlockSheet};
use super::frame::{line, spacer};
use super::lords::{self, Visitor};
use super::orders::{Order, workers};
use super::outlook::{Told, told, value};
use super::pages::Subject;
use super::person::link;
use super::production::words;
use super::{Drawn, Go, Group, Kit, LEAST, Nav, Region, clock, show};
use crate::camera::MainCamera;
use crate::grid::resources::SelectedHexes;
use crate::networking::client::game_client::world_name;
use crate::states::{GameView, Overlay};
use crate::ui::resources::{CellState, UnitSelectionState};
use crate::ui::systems::{get_interior_path, get_terrain_background_path};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

pub const WIDTH: f32 = 380.0;

/// Those to live in.
pub const HOMES: &[BuildingCategoryEnum] = &[BuildingCategoryEnum::Residential];

/// Families of the list of buildings: an icon, and their categories, none for all.
const FAMILIES: [(&str, Key, &[BuildingCategoryEnum]); 7] = {
    use BuildingCategoryEnum::*;
    [
        ("tout", Key::Every, &[]),
        ("maison", Key::Homes, HOMES),
        ("pain", Key::Food, &[Food]),
        ("vache", Key::Animals, &[AnimalBreeding]),
        (
            "marteau",
            Key::Workshops,
            &[SemiSpecialized, Metal, Earth, Wood, Textile, FineArtisan],
        ),
        ("hotel", Key::Services, &[ServiceCombined, ServiceDedicated]),
        ("tour", Key::Equipment, &[Defense, Infrastructure]),
    ]
};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Page {
    #[default]
    Overview,
    /// Choosing what to build, in one family.
    Buildings(usize),
    Building(BuildingTypeEnum),
    Recipes,
    /// Who would do a craft or a harvest, and how.
    Work(Order),
    /// What the field grows next.
    Rotation,
    Demolish,
    StopSite(u64),
}

#[derive(PartialEq)]
pub struct CellSheet {
    pub cell: GridCell,
    pub inside: bool,
    pub page: Page,
    pub title: String,
    /// Its page in the encyclopedia: the building, or the land.
    pub about: Subject,
    /// The species of its forest.
    pub trees: Option<String>,
    pub icon: Option<Handle<Image>>,
    pub picture: Handle<Image>,
    /// The picture is a thumbnail: seen whole, not cut.
    pub thumbnail: bool,
    pub shore: Key,
    /// Quality and state of the building, out of 5.
    pub levels: Option<[f32; 2]>,
    /// Its condition and what it is called, when it is not in good repair.
    pub poor: Option<(i32, &'static str)>,
    /// One for each line of production of the building.
    pub lines: Vec<Option<Task>>,
    /// Other works on the cell: a building site, a harvest.
    pub works: Vec<Task>,
    /// Name, time and gain of what can be gathered.
    pub gathers: Vec<(ResourceSpecificTypeEnum, String, String, i32)>,
    pub someone_here: bool,
    /// People chosen elsewhere, who could come.
    pub could_come: usize,
    pub can_build: bool,
    pub can_found: bool,
    pub built: bool,
    /// The size of the building, and the largest one its cell allows.
    pub size: Option<[u8; 2]>,
    /// It can grow: the building, and its next size.
    pub grows: Option<(BuildingTypeEnum, u8)>,
    /// How far a site is, in percent, whoever builds it.
    pub site: Option<u32>,
    /// Needed by the building or for each recipe.
    pub offers: Vec<Offer>,
    pub plan: Option<Plan>,
    pub field: Option<FieldSheet>,
    pub flock: Option<FlockSheet>,
    /// Of the wild animals.
    pub beasts: Vec<Sign>,
    /// The lords of other players.
    pub lords: Vec<Visitor>,
    /// The cells that a farm works, when it is one.
    pub tends: Option<usize>,
    /// No street reaches the building.
    pub alone: bool,
    /// How far its market is, for a workshop, in cells.
    pub market: Option<u32>,
}

/// Something to build or to make.
#[derive(PartialEq, Clone)]
pub struct Offer {
    pub order: Order,
    pub name: String,
    pub about: Subject,
    pub image: Option<Handle<Image>>,
    pub time: Option<String>,
    pub costs: Vec<Cost>,
    /// The size there is room for on the cell, once the client knows it.
    pub room: Option<Room>,
    /// Why it can't stand there.
    pub refused: Option<String>,
    /// The rank that it asks for, when the domain has not got there yet.
    pub locked: Option<Rank>,
}

/// What a cell leaves to a building.
#[derive(PartialEq, Clone, Copy)]
pub enum Room {
    /// From 1 to 3, or 0 for its main body alone.
    Size(u8),
    /// The same, but a quay would have its back on dry land.
    NoShore(u8),
    None(NoRoom),
}

/// The room for each building on the last cell looked at, as the server will find it.
#[derive(Default)]
pub(super) struct Rooms {
    of: Option<(GridCell, Vec<StreetData>)>,
    found: HashMap<BuildingTypeEnum, Option<Room>>,
}

impl Rooms {
    fn get(&mut self, facts: &Facts, layout: &HexLayout, cell: GridCell, kind: BuildingTypeEnum) -> Option<Room> {
        let chunk = cell.to_chunk_id(layout);
        let terrain = facts.world.get_terrain(&world_name(), &chunk)?;
        let streets = facts.world.streets_for_chunk(&chunk);
        if !self.of.as_ref().is_some_and(|(on, among)| *on == cell && among == streets) {
            *self = Rooms { of: Some((cell, streets.to_vec())), found: HashMap::new() };
        }
        *self.found.entry(kind).or_insert_with(|| {
            Some(match choose(layout, &cell, kind, streets, &terrain.sdf_data) {
                Ok(Some((place, good))) => {
                    let quay = BUILDINGS.get(&kind).is_some_and(|b| b.manner == Manner::Water);
                    if quay && !good { Room::NoShore(place.largest) } else { Room::Size(place.largest) }
                }
                Ok(None) => return None,
                Err(why) => Room::None(why),
            })
        })
    }
}

#[derive(PartialEq, Clone)]
pub struct Cost {
    pub item: i32,
    pub name: String,
    pub need: i32,
    /// Carried by the lord.
    pub have: i32,
}

/// Everyone on the cell before an order, and what they would make of it.
#[derive(PartialEq, Clone)]
pub struct Plan {
    pub name: String,
    pub about: Subject,
    pub icon: &'static str,
    pub hands: Vec<Hand>,
    pub together: Option<All>,
    /// What the player asks of a craft: its pace, and its materials as in `LEAST`.
    pub asks: Option<(Pace, usize)>,
}

/// What those chosen would do together.
#[derive(PartialEq, Clone)]
pub struct All {
    pub time: String,
    /// The stars to expect, and why.
    pub quality: Option<(String, String)>,
    /// Chance in percent.
    pub refusal: i32,
}

#[derive(PartialEq, Clone)]
pub struct Hand {
    pub id: u64,
    pub name: String,
    pub face: Handle<Image>,
    pub chosen: bool,
    /// Once the server has answered.
    pub outcome: Option<HandOutcome>,
}

#[derive(PartialEq, Clone)]
pub struct HandOutcome {
    pub time: String,
    pub speed: Told,
    pub quality: Option<Told>,
    /// Their level, and the one it takes, when it is too low.
    pub too_low: Option<String>,
    pub tired: bool,
    /// In percent.
    pub refusal: i32,
}

/// On the panel of a sheet laid beside its cell.
#[derive(Component)]
pub struct Beside(pub GridCell);

/// The two halves of the line from the cell to its sheet: the edge, and the thread inside.
#[derive(Component)]
pub(super) struct Link;

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<CellSheet>)>,
    facts: Facts,
    mut nav: ResMut<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    selected: Res<SelectedHexes>,
    inside: Res<CellState>,
    chosen: Res<UnitSelectionState>,
    mut last: Local<Option<GridCell>>,
    mut rooms: Local<Rooms>,
    grid: Res<GridConfig>,
    battles: Res<super::battle::Battles>,
) {
    let cell = match view.get() {
        GameView::Cell => inside.cell(),
        GameView::Map => selected.ids.last().map(GridCell::from_hex),
        _ => None,
    }
    .filter(|_| *overlay.get() == Overlay::None && !nav.closed && battles.now.is_none());
    if cell.is_some() && *last != cell {
        *last = cell;
        // While a place is chosen for a building, the sheet goes along from cell to cell.
        let free = cell.is_some_and(|cell| facts.can_build(&cell));
        if !(free && matches!(nav.page, Page::Building(_))) {
            nav.page = Page::Overview;
        }
    }
    let sheet = cell.map(|cell| {
        let data = facts.world.get_cell(&cell);
        let biome = data.map_or(BiomeTypeEnum::Undefined, |data| data.biome);
        use BiomeTypeEnum::*;
        let on_water = matches!(biome, Ocean | DeepOcean | Lake | River);
        let kind = facts.building(&cell);
        let standing = facts.world.get_building(&cell);
        let building = kind.and(standing);
        let production_lines = building.map_or(0, |building| building.production_lines());
        let (mut lines, mut works) = (vec![], vec![]);
        for task in facts.tasks().into_iter().filter(|task| task.cell == cell || task.field == Some(cell)) {
            if lines.len() < production_lines && !task.is_site() && task.field.is_none() {
                lines.push(Some(task));
            } else {
                works.push(task);
            }
        }
        lines.resize(production_lines, None);
        let people = facts.people();
        let lord = facts.player.lord.as_ref().and_then(|l| facts.person(l.id));
        let image = kind.and_then(|kind| facts.building_image(kind));
        let interior = kind.and_then(get_interior_path);
        let thumbnail = interior.is_none() && image.is_some();
        CellSheet {
            cell,
            inside: *view.get() == GameView::Cell,
            page: nav.page,
            title: facts.place(&cell),
            about: kind.map_or(Subject::Land(biome), Subject::Building),
            trees: facts.trees(&cell),
            icon: image.clone(),
            picture: match (interior, &image) {
                (Some(path), _) => kit.theme.image(&path),
                (None, Some(image)) => image.clone(),
                // Most dwellings have no picture.
                (None, None) => kit.theme.image(&get_terrain_background_path(biome)),
            },
            thumbnail,
            shore: match data.map(|data| data.shore_type) {
                None => Key::Unknown,
                Some(_) if on_water => Key::OpenWater,
                Some(ShoreType::None) => Key::Inland,
                Some(ShoreType::Shoreline) => Key::Shoreline,
                Some(ShoreType::Lakebank) => Key::Lakebank,
                Some(ShoreType::Riverbank) => Key::Riverbank,
            },
            levels: building.map(|b| {
                let b = &b.base_data;
                [stars(b.quality), stars(b.condition)]
            }),
            poor: building.and_then(|b| {
                let condition = b.base_data.condition;
                let state = building_level(condition.into());
                (state.speed < 1.0).then_some((condition as i32, state.name_fr.as_str()))
            }),
            lines,
            works,
            gathers: gathers(&facts, biome, kind),
            someone_here: people.iter().any(|person| person.cell == cell),
            could_come: chosen
                .selected_ids()
                .iter()
                .filter_map(|id| facts.person(*id))
                .filter(|person| person.cell != cell)
                .count(),
            can_build: facts.can_build(&cell),
            can_found: facts.player.organization.is_none()
                && lord.is_some_and(|lord| lord.cell == cell),
            built: standing.is_some(),
            size: building.and_then(|b| Some([b.size(), b.base_data.place?.largest.max(1)])),
            grows: building.and_then(|b| Some((kind?, b.next_size()?))),
            site: standing.and_then(|b| b.site()).map(|site| (site.progress(now()) * 100.0) as u32),
            offers: offers(&facts, &nav, cell, kind, |kind| rooms.get(&facts, &grid.layout, cell, kind)),
            plan: plan(&facts, &nav, cell, &chosen),
            field: field::read(&facts, &grid, &cell, nav.page == Page::Rotation),
            flock: flock::read(&facts, &cell),
            beasts: beasts::read(&facts, &grid, &cell),
            lords: lords::read(&facts, &cell),
            tends: building.filter(|_| kind == Some(BuildingTypeEnum::Ferme)).map(|farm| {
                let mine = |field: &&Field| field.farm == Some(farm.base_data.id);
                facts.world.fields().filter(mine).count()
            }),
            alone: facts.domain.isolated.iter().any(|(alone, _)| *alone == cell),
            market: kind.and_then(|kind| {
                let crafts = !facts.game.recipes_for_building(kind.to_id()).is_empty();
                facts.domain.to_market(&cell).filter(|_| crafts)
            }),
        }
    });
    show(&mut commands, &mut kit, &drawn, sheet);
}

/// What F1 is about on a page of the sheet.
pub fn subject(page: Page, facts: &Facts) -> Option<Subject> {
    Some(match page {
        Page::Building(kind) => Subject::Building(kind),
        Page::Work(Order::Craft(id)) => {
            let recipe = facts.game.recipes.iter().find(|recipe| recipe.id == id)?;
            Subject::Item(recipe.result_item_id)
        }
        Page::Work(Order::Gather(resource)) => {
            let mut yields = facts.game.harvest_yields.iter();
            let found = yields.find(|y| y.resource_specific_type_id == resource.to_id())?;
            Subject::Item(found.result_item_id)
        }
        _ => return None,
    })
}

fn plan(facts: &Facts, nav: &Nav, cell: GridCell, chosen: &UnitSelectionState) -> Option<Plan> {
    let Page::Work(order) = nav.page else {
        return None;
    };
    let (name, about, icon, needed) = match order {
        Order::Craft(id) => {
            let recipe = facts.game.recipes.iter().find(|recipe| recipe.id == id)?;
            let name = format!("{} × {}", facts.recipe(id), recipe.result_quantity);
            let about = Subject::Item(recipe.result_item_id);
            (name, about, "production", recipe.required_skill_level)
        }
        Order::Gather(resource) => {
            let found = facts.game.harvest_yields.iter();
            let found = found
                .clone()
                .find(|y| y.resource_specific_type_id == resource.to_id())?;
            (
                gathering(resource, &facts.item(found.result_item_id)),
                Subject::Item(found.result_item_id),
                "arbre",
                0,
            )
        }
        Order::Tend => {
            (Key::TendFields.into(), Subject::Building(BuildingTypeEnum::Ferme), "epi", 0)
        }
        _ => return None,
    };
    let working = workers(facts, chosen.selected_ids(), &cell);
    let forecast = facts.outlook.forecast.as_ref();
    let forecast = forecast.filter(|f| f.asked.cell == cell && Some(f.asked.order) == order.work(nav));
    let time = |seconds: u64| clock::duration(seconds.min(i32::MAX as u64) as i32);
    let percent = |chance: f64| (chance * 100.0).round() as i32;
    let read = |one: &Outcome| HandOutcome {
        time: time(one.seconds),
        speed: told(Key::OfACraftsman, &one.speed, "\u{a0}%", &facts.game),
        quality: one
            .quality
            .as_ref()
            .map(|quality| told(Key::QualityComesFrom, quality, "", &facts.game)),
        too_low: (!one.able).then(|| {
            Key::TooLow
                .with(text::decimal((one.level * 10.0).floor() / 10.0))
                .replacen("{}", &needed.to_string(), 1)
        }),
        tired: one.tired,
        refusal: percent(one.refusal),
    };
    let mut there = facts.people();
    there.retain(|person| person.cell == cell);
    let hands = there.into_iter().map(|person| Hand {
        id: person.id,
        chosen: working.contains(&person.id),
        outcome: forecast
            .and_then(|f| f.each.iter().find(|one| one.unit_id == person.id))
            .map(read),
        name: person.first_name,
        face: person.face,
    });
    Some(Plan {
        name,
        about,
        icon,
        hands: hands.collect(),
        // Those of another choice would mislead.
        together: forecast
            .filter(|f| f.asked.unit_ids == working)
            .and_then(|f| f.together.as_ref())
            .map(|all| All {
                time: time(all.seconds),
                quality: all.range.zip(all.quality.as_ref()).map(|(range, quality)| {
                    let why = told(Key::QualityComesFrom, quality, "", &facts.game).why;
                    // The causes side by side: there is not much height left.
                    let why = why.split_once('\n').map_or(why.clone(), |(title, causes)| {
                        format!("{title}\n{}", causes.replace('\n', " · "))
                    });
                    (expected(range), why)
                }),
                refusal: percent(all.refusal),
            }),
        asks: matches!(order, Order::Craft(_)).then(|| (nav.pace(), nav.at(Group::Least))),
    })
}

/// "2,5 à 3 étoiles"
fn expected((least, most): (f64, f64)) -> String {
    let [least, most] = [least, most].map(|quality| text::decimal(stars(quality as f32).into()));
    Key::ExpectedStars.with(if least == most {
        least
    } else {
        Key::From_To.with(least).replacen("{}", &most, 1)
    })
}

/// Hunting takes an animal of a herd around, rather than what lies there.
fn gathering(resource: ResourceSpecificTypeEnum, item: &str) -> String {
    match resource {
        ResourceSpecificTypeEnum::Game => Key::Hunt.into(),
        _ => Key::Gather.with(item),
    }
}

/// What the land or a building gives. The server gathers anything anywhere: only offer what is
/// really there.
pub fn resources(
    biome: BiomeTypeEnum,
    building: Option<BuildingTypeEnum>,
) -> &'static [ResourceSpecificTypeEnum] {
    use BiomeTypeEnum::*;
    use ResourceSpecificTypeEnum as Resource;
    match (building, biome) {
        (Some(BuildingTypeEnum::Mine), _) => &[Resource::Ore, Resource::Metal],
        (Some(BuildingTypeEnum::Carriere), _) => &[Resource::Mineral],
        (Some(BuildingTypeEnum::SiteExtraction), _) => &[Resource::Mineral, Resource::Clay],
        (Some(BuildingTypeEnum::QuaiPeche), _) => &[Resource::Fish],
        (Some(_), _) => &[],
        (
            None,
            TropicalSeasonalForest
            | TropicalRainForest
            | TropicalDeciduousForest
            | TemperateRainForest
            | Taiga,
        ) => &[Resource::Wood, Resource::Game, Resource::WildFruit],
        _ => &[],
    }
}

fn gathers(
    facts: &Facts,
    biome: BiomeTypeEnum,
    building: Option<BuildingTypeEnum>,
) -> Vec<(ResourceSpecificTypeEnum, String, String, i32)> {
    resources(biome, building)
        .iter()
        .flat_map(|resource| {
            facts
                .game
                .harvest_yields
                .iter()
                .find(|y| y.resource_specific_type_id == resource.to_id())
                .map(|y| {
                    let time = clock::duration(y.duration_seconds);
                    (
                        *resource,
                        facts.item(y.result_item_id),
                        time,
                        y.base_quantity,
                    )
                })
        })
        .collect()
}

impl Offer {
    /// Its picture and its name. In grey with its rank, as long as the domain is too small for it.
    pub fn title(&self, p: &mut ChildSpawnerCommands, theme: &Theme, icon: &str) {
        let (tint, ink) = match self.locked {
            Some(_) => (Color::srgba(0.8, 0.8, 0.8, 0.55), theme::MUTED),
            None => (Color::WHITE, theme::TEXT),
        };
        tinted(p, theme, &self.image, icon, tint);
        p.spawn((Node { flex_grow: 1.0, ..default() }, children![theme.bold(self.name.clone(), 15.0, ink)]));
        if let Some(rank) = self.locked {
            p.spawn(theme.text(rank.name(), theme::MUTED));
            p.spawn(theme.icon("verrou", 16.0, theme::MUTED));
        }
    }
}

pub fn build_offer(facts: &Facts, kind: BuildingTypeEnum) -> Offer {
    Offer {
        order: Order::Build(kind),
        name: facts.building_name(kind),
        about: Subject::Building(kind),
        image: facts.building_image(kind),
        time: (facts.game.building_type(kind))
            .map(|kind| clock::duration(kind.construction_duration_seconds)),
        costs: facts
            .game
            .building_costs(kind.to_id() as i32)
            .iter()
            .map(|c| cost(facts, c.item_id, c.quantity, 0.0))
            .collect(),
        room: None,
        refused: None,
        locked: Some(rank_for(kind)).filter(|rank| *rank > facts.rank()),
    }
}

pub(super) fn cost(facts: &Facts, item: i32, need: i32, least: f64) -> Cost {
    Cost {
        item,
        name: facts.item(item),
        need,
        have: facts.carried(item, least),
    }
}

fn offers(
    facts: &Facts,
    nav: &Nav,
    cell: GridCell,
    kind: Option<BuildingTypeEnum>,
    mut room: impl FnMut(BuildingTypeEnum) -> Option<Room>,
) -> Vec<Offer> {
    let ground = facts.ground();
    let mut offer = |kind| {
        let refused = place(&cell, Wanted::Building(kind), facts.rank(), &|cell| ground.at(cell)).err();
        // What is not known yet, the server will say.
        let refused = refused.filter(|why| *why != Refusal::Unknown);
        let refused = refused.map(|why| why.phrase(facts.domain.other(&cell)));
        Offer { room: room(kind), refused, ..build_offer(facts, kind) }
    };
    let page = nav.page;
    // The list shows what there is; the order, what it may take.
    let least = if matches!(page, Page::Work(_)) { nav.least() } else { 0.0 };
    match (page, kind) {
        (Page::Buildings(family), _) => {
            let kinds = facts.game.buildable(FAMILIES[family].2);
            kinds.map(offer).collect()
        }
        // It grows where it stands.
        (Page::Building(kind), Some(_)) => vec![build_offer(facts, kind)],
        (Page::Building(kind), None) => vec![offer(kind)],
        (Page::Recipes | Page::Work(Order::Craft(_)), Some(kind)) => facts
            .game
            .recipes_for_building(kind.to_id())
            .iter()
            .filter(|recipe| match page {
                Page::Work(order) => order == Order::Craft(recipe.id),
                _ => true,
            })
            .map(|recipe| Offer {
                order: Order::Craft(recipe.id),
                name: format!("{} × {}", facts.recipe(recipe.id), recipe.result_quantity),
                about: Subject::Item(recipe.result_item_id),
                image: None,
                time: Some(clock::duration(recipe.craft_duration_seconds)),
                costs: recipe
                    .ingredients
                    .iter()
                    .map(|i| cost(facts, i.item_id, i.quantity, least))
                    .collect(),
                room: None,
                refused: None,
                locked: None,
            })
            .collect(),
        _ => vec![],
    }
}

impl Region for CellSheet {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        if !self.inside {
            for (height, color) in [(5, theme::OUTLINE), (2, Color::WHITE)] {
                p.spawn((
                    Link,
                    Node {
                        position_type: PositionType::Absolute,
                        height: px(height),
                        ..default()
                    },
                    BackgroundColor(color),
                    Visibility::Hidden,
                ));
            }
        }
        let place = Node {
            position_type: PositionType::Absolute,
            top: px(71),
            right: px(12),
            width: px(WIDTH),
            max_height: vh(88),
            ..default()
        };
        let mut sheet = panel(p, &kit.fabrics, place);
        if !self.inside {
            sheet.insert(Beside(self.cell));
        }
        sheet.with_children(|p| {
            self.identity(p, &theme);
            match self.page {
                Page::Overview => self.overview(p, kit, &theme),
                Page::Buildings(family) => self.choose(p, &theme, family),
                Page::Building(_) => self.confirm(p, &theme),
                Page::Recipes => self.recipes(p, &theme),
                Page::Work(order) => self.before_work(p, kit, &theme, order),
                Page::Rotation => {
                    if let Some(field) = &self.field {
                        field.choose(p, &theme);
                    }
                }
                Page::Demolish => {
                    p.spawn(theme.title(Key::ReallyDemolish, 22.0));
                    p.spawn(theme.text(Key::NoUndo, theme::MUTED));
                    self.answer(p, &theme, Key::Demolish, Order::Demolish, Page::Overview);
                }
                Page::StopSite(action) => {
                    p.spawn(theme.title(Key::ReallyStopSite, 22.0));
                    p.spawn(theme.text(Key::SiteGivesBack, theme::MUTED));
                    self.answer(p, &theme, Key::Stop, Order::Stop(action), Page::Overview);
                }
            }
        });
    }
}

impl CellSheet {
    fn identity(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(row(10.0)).with_children(|p| {
            if let Some(icon) = &self.icon {
                p.spawn((
                    ImageNode::new(icon.clone()),
                    Node {
                        width: px(46),
                        ..default()
                    },
                ));
            }
            p.spawn(Node {
                flex_grow: 1.0,
                ..column(-3.0)
            })
            .with_children(|p| {
                link(
                    p,
                    theme.title(self.title.clone(), theme::TITLE),
                    Go::Read(self.about),
                );
                if let Some(trees) = &self.trees {
                    p.spawn(row(5.0)).with_children(|p| {
                        p.spawn(theme.icon("arbre", 15.0, theme::MUTED));
                        p.spawn(theme.text(trees.clone(), theme::MUTED));
                    });
                }
                p.spawn(row(5.0)).with_children(|p| {
                    let unknown = Key::Unknown;
                    for (icon, value, tip) in [
                        ("littoral", self.shore, None),
                        ("relief", unknown, Some(Key::Altitude)),
                        ("eau", unknown, Some(Key::Water)),
                    ] {
                        let mut fact = p.spawn((
                            Node {
                                margin: px(8).right(),
                                ..row(5.0)
                            },
                            Interaction::default(),
                            children![
                                theme.icon(icon, 15.0, theme::MUTED),
                                theme.text(value, theme::MUTED)
                            ],
                        ));
                        if let Some(tip) = tip {
                            fact.insert(Tooltip(tip.into()));
                        }
                    }
                });
            });
            let (icon, tip, go) = if self.inside {
                ("sortir", Key::Leave, Go::Screen(GameView::Map))
            } else {
                ("entrer", Key::Enter, Go::Enter(self.cell))
            };
            button(p, theme, ButtonLook::Quiet, Some(icon), "", 0.0)
                .insert((Tooltip(tip.into()), go));
            close_button(p, theme).insert(Go::CloseCell);
        });
    }

    fn overview(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        if !self.inside {
            // A strip across the middle of the picture.
            p.spawn(Node {
                height: px(88),
                overflow: Overflow::clip(),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_child((
                ImageNode::new(self.picture.clone()),
                if self.thumbnail {
                    Node {
                        height: percent(100),
                        ..default()
                    }
                } else {
                    Node {
                        width: percent(100),
                        flex_shrink: 0.0,
                        ..default()
                    }
                },
            ));
        }
        self.state(p, theme);
        if let Some((left, name)) = self.poor {
            let color = if left < 25 { theme::BAD } else { theme::TEXT };
            p.spawn(theme.bold(Key::PoorState.with(name).replacen("{}", &left.to_string(), 1), 15.0, color));
        }
        if self.alone {
            p.spawn(theme.bold(Key::NoStreetHere.with(alone_percent()), 15.0, theme::BAD));
        }
        if let Some(cells) = self.market.filter(|cells| *cells > 0) {
            let lost = lost_on_the_way(cells);
            let ink = match way(lost) {
                Way::Green => theme::GOOD,
                Way::Yellow => theme::WARN,
                Way::Red => theme::BAD,
            };
            let words = Key::FarFromMarket.with(cells).replacen("{}", &((lost * 100.0).round()).to_string(), 1);
            p.spawn(theme.text(words, ink));
        }
        if let Some([size, largest]) = self.size {
            let words = Key::SizeHere.with(size).replacen("{}", &largest.to_string(), 1);
            p.spawn(theme.text(words, theme::MUTED));
        }
        if let Some(done) = self.site.filter(|_| !self.works.iter().any(Task::is_site)) {
            slot(p, theme, None, |p| {
                p.spawn(theme.icon("marteau", 22.0, theme::TEXT));
                p.spawn(theme.bold(Key::BeingBuilt.with(done), 15.0, theme::TEXT));
            });
        }
        for (i, line) in self.lines.iter().enumerate() {
            slot(p, theme, Some(i + 1), |p| match line {
                Some(task) => under_way(p, kit, theme, task),
                None => {
                    p.spawn(theme.icon("plus", 16.0, theme::TEXT));
                    p.spawn(theme.bold(Key::FreeLine, 15.0, theme::TEXT));
                }
            });
        }
        for task in &self.works {
            slot(p, theme, None, |p| under_way(p, kit, theme, task));
        }
        if let Some(field) = &self.field {
            field.draw(p, theme);
        }
        if let Some(flock) = &self.flock {
            flock.draw(p, theme);
        }
        for lord in &self.lords {
            lord.draw(p, kit, theme);
        }
        for sign in &self.beasts {
            sign.draw(p, theme);
        }
        if let Some(cells) = self.tends.filter(|cells| *cells > 0) {
            let mut line = slot(p, theme, None, |p| {
                p.spawn(theme.icon("epi", 22.0, theme::TEXT));
                p.spawn(theme.bold(Key::TendFields, 15.0, theme::TEXT));
                spacer(p);
                p.spawn(theme.text(Key::FieldsOfFarm.with(cells), theme::MUTED));
            });
            if self.someone_here {
                line.insert((Button, Hover(theme::WELL, theme::LINE), Go::Page(Page::Work(Order::Tend))));
            }
        }
        for (resource, name, time, quantity) in &self.gathers {
            let mut line = slot(p, theme, None, |p| {
                p.spawn(theme.icon("arbre", 22.0, theme::TEXT));
                p.spawn(Node {
                    flex_grow: 1.0,
                    ..column(-1.0)
                })
                .with_children(|p| {
                    p.spawn(theme.bold(gathering(*resource, name), 15.0, theme::TEXT));
                    time_left(p, theme, time);
                });
                tag(p, theme, match resource {
                    ResourceSpecificTypeEnum::Game => Key::HuntLuck.with((HUNT_LUCK * 100.0).round()),
                    _ => format!("+{quantity}"),
                });
            });
            if self.someone_here {
                line.insert((
                    Button,
                    Hover(theme::WELL, theme::LINE),
                    Go::Page(Page::Work(Order::Gather(*resource))),
                ));
            }
        }
        if !self.someone_here && !(self.gathers.is_empty() && self.lines.is_empty()) {
            p.spawn(theme.text(Key::NobodyHere, theme::MUTED));
        }
        self.actions(p, theme);
    }

    /// Stars, hexagons, and the effects on people that the server does not send yet.
    fn state(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(Node {
            height: px(24),
            ..row(14.0)
        })
        .with_children(|p| {
            for (i, (scale, tip)) in [(Scale::Quality, Key::Quality), (Scale::State, Key::State)]
                .into_iter()
                .enumerate()
            {
                match self.levels {
                    Some(levels) => level(p, theme, scale, levels[i]),
                    None => {
                        let icon = ["etoile", "hexagone"][i];
                        p.spawn((
                            row(5.0),
                            children![
                                theme.icon(icon, 17.0, theme::LINE_STRONG),
                                theme.text(Key::Unknown, theme::MUTED)
                            ],
                        ))
                    }
                }
                .insert((Interaction::default(), Tooltip(tip.into())));
            }
            p.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            for (icon, tip) in [("joie", Key::Mood), ("stress", Key::Stress)] {
                p.spawn((
                    row(5.0),
                    Interaction::default(),
                    Tooltip(tip.into()),
                    children![
                        theme.icon(icon, 18.0, theme::MUTED),
                        theme.text(Key::Unknown, theme::MUTED)
                    ],
                ));
            }
        });
    }

    fn actions(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let main = ButtonLook::Main;
        let come = match self.could_come {
            0 => None,
            1 => Some(Key::SendHere.into()),
            n => Some(Key::SendManyHere.with(n)),
        };
        p.spawn(row(6.0)).with_children(|p| {
            if let Some(come) = &come {
                button(p, theme, ButtonLook::Quiet, Some("bottes"), come, 1.0).insert(Order::Come);
            }
            if self.someone_here && !self.built {
                button(
                    p,
                    theme,
                    ButtonLook::Quiet,
                    Some("oeil"),
                    Key::Explore.fr(),
                    1.0,
                )
                .insert(Order::Explore);
            }
            if self.built {
                button(
                    p,
                    theme,
                    ButtonLook::Quiet,
                    Some("decombres"),
                    Key::Demolish.fr(),
                    1.0,
                )
                .insert(Go::Page(Page::Demolish));
            }
            if let Some(site) = self.works.iter().find_map(|task| task.site) {
                button(p, theme, ButtonLook::Quiet, None, Key::StopSite.fr(), 1.0)
                    .insert(Go::Page(Page::StopSite(site)));
            }
            if let Some((kind, _)) = self.grows {
                button(p, theme, ButtonLook::Quiet, Some("marteau"), Key::Grow.fr(), 1.0)
                    .insert(Go::Page(Page::Building(kind)));
            }
        });
        p.spawn(row(0.0)).with_children(|p| {
            if self.can_found {
                button(p, theme, main, None, Key::FoundHamlet.fr(), 1.0).insert(Order::Found);
            } else if !self.lines.is_empty() {
                button(p, theme, main, None, Key::Make.fr(), 1.0).insert(Go::Page(Page::Recipes));
            } else if self.can_build {
                button(p, theme, main, None, Key::BuildHere.fr(), 1.0)
                    .insert(Go::Page(Page::Buildings(0)));
            }
        });
    }

    /// What each one on the cell would do of it. Touching someone takes them in, or leaves them.
    fn before_work(
        &self,
        p: &mut ChildSpawnerCommands,
        kit: &mut Kit,
        theme: &Theme,
        order: Order,
    ) {
        let Some(plan) = &self.plan else {
            return;
        };
        p.spawn(row(10.0)).with_children(|p| {
            p.spawn(theme.icon(plan.icon, 24.0, theme::TEXT));
            link(
                p,
                theme.title(plan.name.clone(), 23.0),
                Go::Read(plan.about),
            );
        });
        if let Some(offer) = self.offers.first() {
            costs(p, theme, &offer.costs);
        }
        if let Some((pace, least)) = plan.asks {
            p.spawn(row(6.0)).with_children(|p| {
                let all = Pace::ALL.map(text::pace);
                words(p, theme, Group::Pace, &all, pace as usize);
            });
            p.spawn(row(6.0)).with_children(|p| {
                p.spawn(theme.text(Key::LeastAsked, theme::MUTED));
                for (i, (stars, _)) in LEAST.into_iter().enumerate() {
                    let look = if i == least { ButtonLook::Active } else { ButtonLook::Quiet };
                    let go = Go::Tab(Group::Least, i);
                    if stars == 0 {
                        button(p, theme, look, None, Key::AnyQuality.fr(), 0.0).insert(go);
                    } else {
                        button(p, theme, look, Some("etoile"), &stars.to_string(), 0.0)
                            .insert((go, Tooltip(Key::LeastStars.with(stars))));
                    }
                }
            });
        }
        rule(p);
        p.spawn(theme.text(Key::WhoDoesIt, theme::MUTED));
        let crew: Vec<u64> = plan
            .hands
            .iter()
            .filter(|h| h.chosen)
            .map(|h| h.id)
            .collect();
        list(p, "hands", 330, |p| {
            for hand in &plan.hands {
                // At least one stays.
                let mut others: Vec<u64> =
                    crew.iter().copied().filter(|id| *id != hand.id).collect();
                if !hand.chosen || others.is_empty() {
                    others.push(hand.id);
                }
                line(p, hand.chosen, 58.0)
                    .insert(Go::Crew(others))
                    .with_children(|p| {
                        let face = Token {
                            image: Some(hand.face.clone()),
                            ..default()
                        };
                        token(p, &mut kit.tokens, face, vec2(35.0, 40.0));
                        p.spawn(Node {
                            flex_grow: 1.0,
                            flex_basis: px(0),
                            ..column(-1.0)
                        })
                        .with_children(|p| {
                            let ink = if hand.chosen {
                                theme::TEXT
                            } else {
                                theme::MUTED
                            };
                            let name = theme.bold(hand.name.clone(), 15.0, ink);
                            p.spawn((name, TextLayout::new_with_no_wrap()));
                            if let Some(low) = hand.outcome.as_ref().and_then(|o| o.too_low.clone())
                            {
                                p.spawn(theme.text(low, theme::BAD));
                            }
                        });
                        match &hand.outcome {
                            Some(outcome) => promise(p, theme, outcome),
                            None => {
                                p.spawn(theme.text(Key::Unknown, theme::MUTED));
                            }
                        }
                    });
            }
        });
        let time = match &plan.together {
            Some(all) => {
                p.spawn(row(14.0)).with_children(|p| {
                    p.spawn(theme.text(Key::Together.with(&all.time), theme::TEXT));
                    if let Some((stars, _)) = &all.quality {
                        numbered(p, theme, "etoile", stars.clone(), Key::Quality.into());
                    }
                    if all.refusal > 0 {
                        refuses(p, theme, all.refusal);
                    }
                });
                if let Some((_, why)) = &all.quality {
                    p.spawn(theme.text(why.clone(), theme::MUTED));
                }
                Some(&all.time)
            }
            None => None,
        };
        let back = if matches!(order, Order::Craft(_)) {
            Page::Recipes
        } else {
            Page::Overview
        };
        let word = time.map_or(Key::Launch.into(), |time| Key::LaunchFor.with(time));
        p.spawn(row(6.0)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, None, Key::Back.fr(), 1.0).insert(Go::Page(back));
            button(p, theme, ButtonLook::Main, None, &word, 1.4).insert(order);
        });
    }

    fn choose(&self, p: &mut ChildSpawnerCommands, theme: &Theme, family: usize) {
        p.spawn(row(5.0)).with_children(|p| {
            for (i, (icon, name, _)) in FAMILIES.iter().enumerate() {
                let look = if i == family {
                    ButtonLook::Active
                } else {
                    ButtonLook::Quiet
                };
                button(p, theme, look, Some(icon), "", 1.0)
                    .insert((Go::Page(Page::Buildings(i)), Tooltip((*name).into())));
            }
        });
        p.spawn(row(8.0)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, Some("retour"), "", 0.0)
                .insert((Go::Page(Page::Overview), Tooltip(Key::Back.into())));
            p.spawn(theme.bold(FAMILIES[family].1, 15.0, theme::TEXT));
        });
        list(p, "offers", 420, |p| {
            for offer in &self.offers {
                let Order::Build(kind) = offer.order else {
                    continue;
                };
                table_row(p)
                    .insert((
                        Button,
                        Hover(Color::NONE, theme::LINE),
                        BackgroundColor(Color::NONE),
                        Go::Page(Page::Building(kind)),
                    ))
                    .with_children(|p| {
                        offer.title(p, theme, "marteau");
                        if offer.locked.is_some() {
                            return;
                        }
                        if let Some(why) = &offer.refused {
                            p.spawn(theme.text(why.clone(), theme::BAD));
                        } else if let Some(room) = offer.room {
                            let (words, ink) = match room {
                                Room::Size(0) | Room::NoShore(0) => (Key::BodyOnly.into(), theme::MUTED),
                                Room::Size(size) => (Key::SmallRoom.with(size), theme::MUTED),
                                Room::NoShore(size) => (Key::SmallRoom.with(size), theme::BAD),
                                Room::None(NoRoom::Streets) => (Key::NoRoom.into(), theme::BAD),
                                Room::None(NoRoom::Water) => (Key::InWater.into(), theme::BAD),
                            };
                            p.spawn(theme.text(words, ink));
                        }
                        if offer.costs.iter().all(|cost| cost.have >= cost.need) {
                            p.spawn(theme.icon("ok", 16.0, theme::GOOD));
                        }
                    });
            }
        });
    }

    fn confirm(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let Some(offer) = self.offers.first() else {
            return;
        };
        p.spawn(row(10.0)).with_children(|p| {
            picture(p, theme, &offer.image, "marteau");
            link(
                p,
                theme.title(offer.name.clone(), 23.0),
                Go::Read(offer.about),
            );
        });
        if let Some((_, size)) = self.grows {
            p.spawn(theme.text(Key::GrowTo.with(size), theme::TEXT));
        }
        if let Some(why) = &offer.refused {
            p.spawn(theme.bold(why.clone(), 15.0, theme::BAD));
        } else if let Some(room) = offer.room {
            let words = match room {
                Room::Size(0) | Room::NoShore(0) => Key::RoomForBody.into(),
                Room::Size(size) | Room::NoShore(size) => Key::RoomFor.with(size),
                Room::None(NoRoom::Streets) => Key::NoRoomHere.into(),
                Room::None(NoRoom::Water) => Key::OnWater.into(),
            };
            p.spawn(theme.text(words, if matches!(room, Room::None(_)) { theme::BAD } else { theme::TEXT }));
            if matches!(room, Room::NoShore(_)) {
                p.spawn(theme.text(Key::NoShore, theme::BAD));
            }
        }
        if let Some(time) = &offer.time {
            time_left(p, theme, time);
        }
        rule(p);
        p.spawn(theme.text(Key::Materials, theme::MUTED));
        costs(p, theme, &offer.costs);
        let back = if self.grows.is_some() { Page::Overview } else { Page::Buildings(0) };
        if offer.refused.is_some() {
            p.spawn(theme.text(Key::TouchFreeCell, theme::MUTED));
            p.spawn(row(6.0)).with_children(|p| {
                button(p, theme, ButtonLook::Quiet, None, Key::Back.fr(), 1.0).insert(Go::Page(back));
            });
            return;
        }
        self.answer(p, theme, Key::Launch, offer.order, back);
    }

    fn answer(
        &self,
        p: &mut ChildSpawnerCommands,
        theme: &Theme,
        word: Key,
        order: Order,
        back: Page,
    ) {
        p.spawn(row(6.0)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, None, Key::Back.fr(), 1.0).insert(Go::Page(back));
            button(p, theme, ButtonLook::Main, None, word.fr(), 1.0).insert(order);
        });
    }

    fn recipes(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(row(8.0)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, Some("retour"), "", 0.0)
                .insert((Go::Page(Page::Overview), Tooltip(Key::Back.into())));
            p.spawn(theme.title(Key::Make, 23.0));
        });
        if self.offers.is_empty() {
            p.spawn(theme.text(Key::NoRecipe, theme::MUTED));
        }
        list(p, "offers", 420, |p| {
            for offer in &self.offers {
                p.spawn((
                    Node {
                        padding: px(9).vertical(),
                        border: px(1).bottom(),
                        flex_shrink: 0.0,
                        ..column(4.0)
                    },
                    BorderColor::all(theme::LINE),
                ))
                .with_children(|p| {
                    p.spawn(row(10.0)).with_children(|p| {
                        p.spawn(Node {
                            flex_grow: 1.0,
                            ..column(0.0)
                        })
                        .with_children(|p| {
                            let name = theme.bold(offer.name.clone(), 15.0, theme::TEXT);
                            link(p, name, Go::Read(offer.about));
                            if let Some(time) = &offer.time {
                                time_left(p, theme, time);
                            }
                        });
                        if self.someone_here {
                            button(p, theme, ButtonLook::Quiet, None, Key::Choose.fr(), 0.0)
                                .insert(Go::Page(Page::Work(offer.order)));
                        }
                    });
                    costs(p, theme, &offer.costs);
                });
            }
        });
        if !self.someone_here {
            p.spawn(theme.text(Key::NobodyHere, theme::MUTED));
        }
    }
}

/// Time, quality and risk of someone.
fn promise(p: &mut ChildSpawnerCommands, theme: &Theme, outcome: &HandOutcome) {
    if outcome.refusal > 0 {
        refuses(p, theme, outcome.refusal);
    } else if outcome.tired {
        numbered(p, theme, "energie", String::new(), Key::RestsFirst.into());
    }
    if let Some(quality) = &outcome.quality {
        numbered(
            p,
            theme,
            "etoile",
            quality.value.to_string(),
            quality.why.clone(),
        );
    }
    let speed = format!(
        "{} : {}\u{a0}%\n{}",
        Key::WorkSpeed.fr(),
        outcome.speed.value,
        outcome.speed.why
    );
    numbered(p, theme, "sablier", outcome.time.clone(), speed);
}

fn refuses(p: &mut ChildSpawnerCommands, theme: &Theme, percent: i32) {
    value(p, theme, format!("{percent}\u{a0}%"), true).insert((
        Interaction::default(),
        Tooltip(Key::MayRefuse.with(percent)),
    ));
}

/// An icon, a number, and why.
fn numbered(p: &mut ChildSpawnerCommands, theme: &Theme, icon: &str, words: String, why: String) {
    p.spawn((
        row(4.0),
        Interaction::default(),
        Tooltip(why),
        children![
            theme.icon(icon, 14.0, theme::MUTED),
            (
                theme.bold(words, 15.0, theme::TEXT),
                TextLayout::new_with_no_wrap()
            )
        ],
    ));
}

/// A list that scrolls past `height`.
pub fn list(
    p: &mut ChildSpawnerCommands,
    name: &str,
    height: i32,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) {
    scroll_list(p, name)
        .insert(Node {
            overflow: Overflow::scroll_y(),
            max_height: px(height),
            min_height: px(0),
            ..column(0.0)
        })
        .with_children(fill);
}

/// A line of a sheet, on a darker ground, with its number.
pub(super) fn slot<'a>(
    p: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    number: Option<usize>,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) -> EntityCommands<'a> {
    let node = Node {
        min_height: px(48),
        padding: UiRect::axes(px(10), px(4)),
        ..row(11.0)
    };
    let mut line = well(p, node);
    line.with_children(|p| {
        if let Some(number) = number {
            p.spawn(theme.bold(number.to_string(), 14.0, theme::ACCENT));
        }
        fill(p);
    });
    line
}

/// What something takes, on the right of its line: red when there is not enough.
pub(super) fn price(p: &mut ChildSpawnerCommands, theme: &Theme, cost: &Option<Cost>) {
    if let Some(cost) = cost {
        let ink = if cost.have < cost.need { theme::BAD } else { theme::TEXT };
        p.spawn(theme.bold(format!("{} × {}", cost.need, cost.name), 15.0, ink));
    }
}

/// A task with its people: its name, the bar, when it ends.
pub fn under_way(p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, task: &Task) {
    p.spawn(theme.icon(task.icon, 22.0, theme::TEXT));
    p.spawn(Node {
        flex_grow: 1.0,
        ..column(4.0)
    })
    .with_children(|p| {
        p.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            ..row(6.0)
        })
        .with_children(|p| {
            p.spawn(theme.bold(task.name.clone(), 15.0, theme::TEXT));
            time_left(p, theme, &task.end);
        });
        gauge(p, task.done as f32 / 100.0, theme::GOOD);
    });
    for (id, face) in task.people.iter().take(3) {
        token(
            p,
            &mut kit.tokens,
            Token {
                image: Some(face.clone()),
                ..default()
            },
            vec2(32.0, 37.0),
        )
        .insert((Button, Go::Person(*id)));
    }
    end_now(p, theme, task);
}

/// The button that stops a work, and the one that ends an action at once: debug only.
pub fn end_now(p: &mut ChildSpawnerCommands, theme: &Theme, task: &Task) {
    if let Some(action) = task.work {
        button(p, theme, ButtonLook::Quiet, None, Key::Stop.fr(), 0.0)
            .insert((Order::Stop(action), Tooltip(Key::StopWork.into())));
    }
    if let Some(action) = task.token {
        button(p, theme, ButtonLook::Quiet, None, Key::Token.fr(), 0.0)
            .insert((Order::Finish(action), Tooltip(Key::EndNow.into())));
    }
}

pub fn time_left(p: &mut ChildSpawnerCommands, theme: &Theme, time: &str) {
    p.spawn((
        row(5.0),
        children![
            theme.icon("sablier", 13.0, theme::MUTED),
            theme.text(time, theme::MUTED)
        ],
    ));
}

/// The picture of a building in a list, or an icon.
pub fn picture(
    p: &mut ChildSpawnerCommands,
    theme: &Theme,
    image: &Option<Handle<Image>>,
    icon: &str,
) {
    tinted(p, theme, image, icon, Color::WHITE);
}

fn tinted(p: &mut ChildSpawnerCommands, theme: &Theme, image: &Option<Handle<Image>>, icon: &str, tint: Color) {
    p.spawn(Node {
        width: px(44),
        justify_content: JustifyContent::Center,
        flex_shrink: 0.0,
        margin: px(8).right(),
        ..row(0.0)
    })
    .with_children(|p| match image {
        Some(image) => {
            p.spawn((
                ImageNode::new(image.clone()).with_color(tint),
                Node {
                    max_width: px(42),
                    max_height: px(38),
                    ..default()
                },
            ));
        }
        None => {
            p.spawn(theme.icon(icon, 24.0, theme::TEXT));
        }
    });
}

/// What is needed and what the lord carries. What lacks also has an icon.
pub fn costs(p: &mut ChildSpawnerCommands, theme: &Theme, costs: &[Cost]) {
    if costs.is_empty() {
        p.spawn(theme.text(Key::NoCost, theme::MUTED));
    }
    p.spawn(Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(4),
        ..row(6.0)
    })
    .with_children(|p| {
        for Cost {
            item,
            name,
            need,
            have,
        } in costs
        {
            let enough = have >= need;
            let node = Node {
                padding: UiRect::axes(px(8), px(3)),
                ..row(6.0)
            };
            well(p, node).with_children(|p| {
                let (icon, color) = if enough {
                    ("ok", theme::GOOD)
                } else {
                    ("alerte", theme::BAD)
                };
                p.spawn(theme.icon(icon, 13.0, color));
                link(
                    p,
                    theme.text(name.clone(), theme::TEXT),
                    Go::Read(Subject::Item(*item)),
                );
                p.spawn(theme.bold(format!("{have} / {need}"), 15.0, color));
            });
        }
    });
}

/// Keep the sheet on the side of its cell where there is room, and the line between them.
pub(super) fn follow_cell(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    grid: Res<GridConfig>,
    mut sheet: Single<(&Beside, &mut Node, &ComputedNode)>,
    mut links: Query<(&mut Node, &mut Visibility), (With<Link>, Without<Beside>)>,
) {
    let (beside, node, computed) = &mut *sheet;
    let center = grid.layout.hex_to_world_pos(beside.0.to_hex());
    let screen = |point: Vec2| camera.0.world_to_viewport(camera.1, point.extend(0.0)).ok();
    let half_hex = shared::constants::HEX_SIZE;
    let (Some(cell), Some(edge)) = (screen(center), screen(center + Vec2::X * half_hex)) else {
        return;
    };
    let half = (edge.x - cell.x).abs();
    let last = window.width() - 12.0 - WIDTH;
    let near = half + 39.0;
    let on_the_right = cell.x + near <= last;
    let left = if on_the_right {
        (cell.x + 263.0_f32.max(near)).min(last)
    } else {
        cell.x - near - WIDTH
    }
    .clamp(12.0, last);
    if node.left != px(left) {
        node.left = px(left);
        node.right = auto();
    }
    let height = computed.size().y * computed.inverse_scale_factor();
    let (from, to) = if on_the_right {
        (cell.x + half, left)
    } else {
        (left + WIDTH, cell.x - half)
    };
    let linked = to > from && (75.0..71.0 + height).contains(&cell.y);
    for (i, (mut link, mut visibility)) in links.iter_mut().enumerate() {
        visibility.set_if_neq(if linked {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let top = cell.y - [2.5, 1.0][i.min(1)];
        if link.left != px(from) || link.top != px(top) || link.width != px(to - from) {
            (link.left, link.top, link.width) = (px(from), px(top), px(to - from));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::facts::FRENCH;
    use super::*;

    #[test]
    fn a_building_of_the_menu_is_in_one_family() {
        let game = crate::ui::sample::game();
        let every: Vec<_> = game.buildable(&[]).collect();
        // The 47 of the kit, the hut and the cottage.
        assert_eq!(every.len(), 49);
        for kind in every {
            let families = FAMILIES[1..].iter();
            let families = families.filter(|family| game.buildable(family.2).any(|k| k == kind));
            assert_eq!(families.count(), 1, "{kind:?}");
            assert!(!game.building_type_name(kind.to_id().into(), FRENCH).contains('#'));
        }
    }
}
