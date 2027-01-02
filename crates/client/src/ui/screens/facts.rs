//! What the client knows, in the words of the interface.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use shared::atlas::BuildingAtlas;
use shared::farming::Plant;
use shared::grid::GridCell;
use shared::protocol::combat::Face;
use shared::territory::{Land, is_water, Rank};
use shared::{
    ActionStatusEnum, BiomeTypeEnum, BuildingTypeEnum, ProfessionEnum, UnitData,
};

use super::clock;
use super::outlook::{Outlook, State};
use super::fight::Fights;
use super::lords::Lords;
use super::pages;
use crate::state::resources::*;
use crate::ui::text::{self, Key};

/// The language of the names sent by the server.
pub const FRENCH: i16 = 1;

#[derive(SystemParam)]
pub struct Facts<'w> {
    pub player: Res<'w, PlayerInfo>,
    pub units: Res<'w, UnitsDataCache>,
    pub actions: Res<'w, ActionTracker>,
    pub game: Res<'w, GameDataCache>,
    pub world: Res<'w, WorldCache>,
    pub stock: Res<'w, InventoryCache>,
    pub outlook: Res<'w, Outlook>,
    pub wildlife: Res<'w, Wildlife>,
    pub flocks: Res<'w, Flocks>,
    pub lords: Res<'w, Lords>,
    pub domain: Res<'w, Domain>,
    pub expansion: Res<'w, super::extend::Expansion>,
    pub standing: Res<'w, super::lands::Known>,
    atlas: Res<'w, BuildingAtlas>,
    portraits: Res<'w, Portraits>,
    assets: Res<'w, AssetServer>,
}

#[derive(Clone, PartialEq)]
pub struct Person {
    pub id: u64,
    pub name: String,
    pub first_name: String,
    pub job: ProfessionEnum,
    pub face: Handle<Image>,
    pub task: Option<Task>,
    pub cell: GridCell,
    pub place: String,
    /// As the server last said.
    pub state: Option<Arc<State>>,
    pub coins: i64,
    pub lord: bool,
    pub mine: bool,
}

impl Person {
    pub fn job_name(&self) -> &'static str {
        if self.lord {
            Key::Lord.fr()
        } else {
            self.job.to_name_fr()
        }
    }
}

/// Something under way on a cell.
#[derive(Clone, PartialEq)]
pub struct Task {
    /// Its number, when it may be ended at once: dev mode only.
    pub token: Option<u64>,
    /// Its number, when it repeats until the player stops it.
    pub work: Option<u64>,
    /// Its number, when it is the site of a building.
    pub site: Option<u64>,
    pub name: String,
    pub icon: &'static str,
    /// In percent, so that a sheet is not drawn again for nothing.
    pub done: u32,
    pub end: String,
    pub cell: GridCell,
    pub place: String,
    pub people: Vec<(u64, Handle<Image>)>,
    /// The field they are on, for a farm's work.
    pub field: Option<GridCell>,
}

impl Task {
    /// Something being built, rather than made or learnt.
    pub fn is_site(&self) -> bool {
        matches!(self.icon, "route" | "marteau")
    }
}

/// See `Facts::ground`.
pub struct Ground<'a> {
    world: &'a WorldCache,
    domain: &'a Domain,
    crossed: HashSet<GridCell>,
    /// The two ends of each piece of street.
    pub pieces: Vec<[GridCell; 2]>,
}

impl Ground<'_> {
    pub fn at(&self, cell: &GridCell) -> Option<Land> {
        let data = self.world.get_cell(cell).filter(|data| data.biome != BiomeTypeEnum::Undefined)?;
        Some(Land {
            biome: data.biome,
            owner: self.domain.owner(cell)?,
            built: self.world.get_building(cell).and_then(|building| building.to_building_type()),
            field: self.world.field(cell).is_some(),
            street: self.crossed.contains(cell),
        })
    }

    /// The cells where a street may start, if the land lets it.
    pub fn beside_streets(&self) -> HashSet<GridCell> {
        let camps = self.world.loaded_buildings().filter(|one| one.to_building_type() == Some(BuildingTypeEnum::Campement));
        let from = self.crossed.iter().copied().chain(camps.map(|camp| camp.base_data.cell));
        from.flat_map(|cell| cell.neighbors().into_iter().chain([cell])).collect()
    }
}

impl Facts<'_> {
    fn is_mine(&self, unit: &UnitData) -> bool {
        let me = self.player.lord.as_ref().and_then(|lord| lord.player_id);
        // The people of the domain belong to nobody in particular.
        unit.player_id.is_none() || unit.player_id == me
    }

    /// Ours: the lord first, then by name.
    pub fn people(&self) -> Vec<Person> {
        let mut people = self.everyone();
        people.retain(|person| person.mine);
        people.sort_by(|a, b| b.lord.cmp(&a.lord).then_with(|| a.name.cmp(&b.name)));
        people
    }

    /// Everyone known, those of other players too.
    pub fn everyone(&self) -> Vec<Person> {
        self.units
            .get_all_unit_ids()
            .into_iter()
            .filter_map(|id| self.person(id))
            .collect()
    }

    pub fn person(&self, id: u64) -> Option<Person> {
        self.units.get_unit(id).map(|unit| self.describe(unit))
    }

    fn describe(&self, unit: &UnitData) -> Person {
        Person {
            id: unit.id,
            name: unit.full_name(),
            first_name: unit.first_name.clone(),
            job: unit.profession,
            face: self.face(unit),
            task: self
                .tasks()
                .into_iter()
                .find(|task| task.people.iter().any(|(id, _)| *id == unit.id)),
            cell: unit.current_cell,
            place: self.place(&unit.current_cell),
            state: self.outlook.people.get(&unit.id).cloned(),
            coins: unit.money,
            lord: unit.is_lord,
            mine: self.is_mine(unit),
        }
    }

    fn face(&self, unit: &UnitData) -> Handle<Image> {
        unit.parse_portrait_layers()
            .and_then(|layers| self.portraits.0.get(&layers).cloned())
            .unwrap_or_else(|| self.portrait(unit.avatar_url.as_deref()))
    }

    /// Of someone this client may not know.
    pub fn face_of(&self, face: &Face) -> Handle<Image> {
        let layers = face.layers.as_deref().and_then(UnitData::read_layers);
        let made = layers.and_then(|layers| self.portraits.0.get(&layers).cloned());
        made.unwrap_or_else(|| self.portrait(face.avatar.as_deref()))
    }

    pub fn portrait(&self, path: Option<&str>) -> Handle<Image> {
        self.assets
            .load(path.unwrap_or("ui/icons/unit_placeholder.png").to_owned())
    }

    /// Everything of ours that is waiting or under way, the first to end first.
    pub fn tasks(&self) -> Vec<Task> {
        let now = now();
        let me = self.player.lord.as_ref().and_then(|lord| lord.player_id);
        let mut actions: Vec<_> = self
            .actions
            .get_all_actions()
            .filter(|a| {
                matches!(
                    a.status,
                    ActionStatusEnum::Pending
                        | ActionStatusEnum::InProgress
                        | ActionStatusEnum::Resting
                ) && Some(a.player_id) == me
                    && a.completion_time + 5 > now
            })
            .collect();
        actions.sort_by_key(|a| (a.completion_time, a.action_id));
        let away = self.expansion.now.team.as_ref().map(|team| self.surveying(team, now));
        actions
            .into_iter()
            .map(|a| (a, a.status == ActionStatusEnum::Resting))
            .map(|(a, rests)| Task {
                // Founding is not among the server's actions, and rest takes its time: these can't
                // be ended.
                token: (self.game.dev_mode && !rests && a.action_type != shared::ActionTypeEnum::FoundHamlet)
                    .then_some(a.action_id),
                work: a.action_type.is_work().then_some(a.action_id),
                site: (a.action_type == shared::ActionTypeEnum::BuildBuilding).then_some(a.action_id),
                name: a
                    .action_name
                    .clone()
                    .map(|name| if rests { text::rests(&name) } else { name })
                    .unwrap_or_else(|| a.action_type.to_name().into()),
                icon: match a.action_type {
                    shared::ActionTypeEnum::BuildRoad => "route",
                    shared::ActionTypeEnum::MoveUnit => "bottes",
                    shared::ActionTypeEnum::HarvestResource => "pousse",
                    shared::ActionTypeEnum::Repair => "usure",
                    shared::ActionTypeEnum::Farm => "epi",
                    shared::ActionTypeEnum::Guard => "bouclier",
                    shared::ActionTypeEnum::TrainUnit => "ecole",
                    shared::ActionTypeEnum::CraftResource => "production",
                    _ => "marteau",
                },
                done: (a.progress(now) * 100.0) as u32,
                end: clock::until(now, a.completion_time),
                cell: a.cell,
                place: self.place(&a.cell),
                people: a
                    .unit_ids
                    .iter()
                    .filter_map(|id| self.units.get_unit(*id))
                    .map(|unit| (unit.id, self.face(unit)))
                    .collect(),
                field: a.field,
            })
            .chain(away)
            .collect()
    }

    /// The team that marks out a parcel. It is done at the latest then, maybe sooner.
    fn surveying(&self, team: &shared::protocol::survey::TeamView, now: u64) -> Task {
        Task {
            token: None,
            work: None,
            site: None,
            name: Key::MarkingOut.into(),
            icon: "drapeau",
            done: 0,
            end: clock::until(now, team.back[1] as u64),
            cell: team.cell,
            place: self.land(&team.cell),
            people: (team.people.iter().filter_map(|id| self.units.get_unit(*id)))
                .map(|unit| (unit.id, self.face(unit)))
                .collect(),
            field: None,
        }
    }

    /// Whether what the server says of the land or of the people has just changed.
    pub fn changed(&self) -> bool {
        self.world.is_changed() || self.domain.is_changed() || self.game.is_changed() || self.outlook.is_changed()
    }

    /// The one that the player builds with: what the server checks.
    pub fn rank(&self) -> Rank {
        self.player.organization.as_ref().map_or(Rank::Hamlet, |domain| Rank::of(domain.organization_type))
    }

    /// The building of a cell, a site included, its field, or its land.
    pub fn place(&self, cell: &GridCell) -> String {
        match self.world.get_building(cell).and_then(|b| b.to_building_type()) {
            Some(kind) => self.building_name(kind),
            None => match self.world.field(cell).and_then(|field| field.crop) {
                Some(plant) => Key::FieldOf.with(self.plant_name(plant)),
                None => self.land(cell),
            },
        }
    }

    pub fn land(&self, cell: &GridCell) -> String {
        self.world
            .get_cell(cell)
            .map_or(Key::CellNotSeen.fr(), |data| text::biome(data.biome))
            .into()
    }

    /// The species of the forest, the main one first.
    pub fn trees(&self, cell: &GridCell) -> Option<String> {
        if self.world.get_building(cell).is_some() || self.world.field(cell).is_some() {
            return None;
        }
        let forest = self.world.get_cell(cell)?.forest.filter(|forest| forest.density > 0.0)?;
        text::list(forest.species.iter().filter_map(|id| self.game.tree_name(*id, FRENCH)))
    }

    /// What people built there, once it is finished.
    pub fn building(&self, cell: &GridCell) -> Option<BuildingTypeEnum> {
        self.world.get_building(cell).and_then(|b| b.in_use())
    }

    /// Land seen, with nothing on it: dry, or against the shore for a quay. The list of buildings
    /// says what forbids each of them there.
    pub fn can_build(&self, cell: &GridCell) -> bool {
        let dry = |cell: &GridCell| {
            let seen = self.world.get_cell(cell).filter(|data| data.biome != BiomeTypeEnum::Undefined);
            seen.map(|data| !is_water(data.biome))
        };
        self.world.get_building(cell).is_none()
            && self.world.field(cell).is_none()
            && dry(cell).is_some_and(|here| here || cell.neighbors().iter().any(|next| dry(next) == Some(true)))
    }

    /// The land as the rule of `shared::territory` reads it.
    pub fn ground(&self) -> Ground<'_> {
        let pieces: Vec<_> = self.world.streets().map(|street| street.cells).collect();
        Ground {
            world: &self.world,
            domain: &self.domain,
            crossed: pieces.iter().flatten().copied().collect(),
            pieces,
        }
    }

    /// What the encyclopedia tells of the domain.
    pub fn home(&self) -> pages::Home {
        let lord = self.player.lord.as_ref().map_or(0, |lord| lord.id);
        let carried = self.stock.get_inventory(lord).into_iter().flatten();
        let places = self.world.loaded_buildings().filter_map(|building| {
            let cell = building.base_data.cell;
            Some((self.building(&cell)?, cell))
        });
        let mut places: Vec<_> = places.collect();
        places.sort_by_key(|(_, cell)| (cell.q, cell.r));
        pages::Home {
            people: self.people(),
            stock: carried.map(|item| (item.item_id, item.quantity)).collect(),
            places,
            rank: self.player.organization.as_ref().map(|domain| domain.organization_type),
        }
    }

    pub fn building_name(&self, kind: BuildingTypeEnum) -> String {
        self.game.building_type_name(kind.to_id().into(), FRENCH)
    }

    pub fn building_image(&self, kind: BuildingTypeEnum) -> Option<Handle<Image>> {
        self.atlas.get_sprite(kind, 0).cloned()
    }

    /// A crop, or fruit trees.
    pub fn plant_name(&self, id: i16) -> String {
        let name = match self.game.farming.plant(id) {
            Some(Plant::Orchard(orchard)) => self.game.tree_name(orchard.params.tree_type_id, FRENCH),
            _ => self.game.name("crop", id.into(), FRENCH),
        };
        name.unwrap_or_else(|| Key::Unknown.into())
    }

    /// How long the domain can eat with what it has.
    pub fn reserves(&self) -> Option<String> {
        const DAY: u64 = 86_400;
        let left = self.outlook.domain.as_ref()?.reserves?;
        Some(match left / DAY {
            0..2 => clock::duration(left as i32),
            days => Key::SomeDays.with(days),
        })
    }

    pub fn item(&self, id: i32) -> String {
        self.game.item_name(id, FRENCH)
    }

    pub fn skill(&self, id: i16) -> String {
        self.game.name("skill", id.into(), FRENCH).unwrap_or_else(|| Key::Unknown.into())
    }

    pub fn family(&self, id: i16) -> String {
        self.game.name("skill_family", id.into(), FRENCH).unwrap_or_else(|| Key::Unknown.into())
    }

    pub fn recipe(&self, id: i32) -> String {
        self.game.recipe_name(id, FRENCH)
    }

    /// What fences are made of, when the server has told of it.
    pub fn wood(&self) -> Option<i32> {
        let wood = shared::ResourceSpecificTypeEnum::Wood.to_id();
        self.game.harvest_yields.iter().find(|y| y.resource_specific_type_id == wood).map(|y| y.result_item_id)
    }

    /// How many of an item the lord and their farms have, of this quality at least: that is where
    /// costs are taken from.
    pub fn carried(&self, item: i32, least: f64) -> i32 {
        let lord = self.player.lord.as_ref().map_or(0, |lord| lord.id);
        self.stock.get_inventory(lord).map_or(0, |items| {
            items
                .iter()
                .filter(|i| i.item_id == item && f64::from(i.quality) >= least)
                .map(|i| i.quantity)
                .sum()
        })
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// The lords' faces, made once from their four layers.
#[derive(Resource, Default)]
pub struct Portraits(HashMap<[usize; 4], Handle<Image>>);

pub(super) fn paint_portraits(
    units: Res<UnitsDataCache>,
    lords: Res<Lords>,
    fights: Res<Fights>,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut portraits: ResMut<Portraits>,
    // Kept here while they load.
    mut loading: Local<HashMap<[usize; 4], [Handle<Image>; 4]>>,
) {
    let known = units.get_all_unit_ids().into_iter().filter_map(|id| units.get_unit(id)?.parse_portrait_layers());
    let duels = fights.all.values().filter_map(|(fight, _)| fight.duel.as_ref());
    let faces = duels.flat_map(|duel| &duel.lords).map(|lord| &lord.face);
    let faces = faces.chain(lords.0.iter().map(|lord| &lord.look.face));
    let others = faces.filter_map(|face| UnitData::read_layers(face.layers.as_deref()?));
    for layers in known.chain(others) {
        if portraits.0.contains_key(&layers) {
            continue;
        }
        let handles = loading.entry(layers).or_insert_with(|| {
            let names = ["bust", "face", "clothes", "hair"];
            std::array::from_fn(|i| {
                let (name, n) = (names[i], layers[i] + 1);
                assets.load(format!("sprites/character/layers/{name}/{name}_{n:02}.png"))
            })
        });
        let loaded: Vec<_> = handles.iter().filter_map(|h| images.get(h)).collect();
        if loaded.len() == handles.len()
            && let Some(image) = stack(&loaded)
        {
            portraits.0.insert(layers, images.add(image));
            loading.remove(&layers);
        }
    }
}

/// Lay square images on top of each other, reduced to the size of a portrait.
fn stack(layers: &[&Image]) -> Option<Image> {
    const SIDE: usize = 256;
    let mut pixels = vec![Vec4::ZERO; SIDE * SIDE]; // premultiplied
    for layer in layers {
        let (width, data) = (layer.width() as usize, layer.data.as_ref()?);
        let step = (width / SIDE).max(1);
        for (i, under) in pixels.iter_mut().enumerate() {
            let (left, top) = (i % SIDE * width / SIDE, i / SIDE * width / SIDE);
            let mut over = Vec4::ZERO;
            for at in (0..step * step).map(|k| (top + k / step) * width + left + k % step) {
                let [r, g, b, a] = *data.get(at * 4..)?.first_chunk::<4>()?;
                let a = a as f32 / 255.0;
                over += vec4(r as f32 * a, g as f32 * a, b as f32 * a, a);
            }
            over /= (step * step) as f32;
            *under = over + *under * (1.0 - over.w);
        }
    }
    let data = pixels.iter().flat_map(|p| {
        let color = p.truncate() / p.w.max(0.001);
        [
            color.x as u8,
            color.y as u8,
            color.z as u8,
            (p.w * 255.0) as u8,
        ]
    });
    Some(Image::new(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data.collect(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}
