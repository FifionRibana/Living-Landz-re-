//! What each page of the encyclopedia says. A page is made from the tables and the rules of the
//! game, plus one translated sentence: no number is written here.

use bevy::prelude::*;
use shared::goods::{Making, WEAR};
use shared::grid::GridCell;
use shared::people::settings::*;
use shared::people::{
    Link, Need, Stat, Stats, StressLevel, Trait, cap, comforts, hours_for, soothes,
};
use shared::protocol::{HarvestYieldNet, ItemDefinitionNet, RecipeNet};
use shared::territory::Rank;
use shared::{
    BiomeTypeEnum, BuildingTypeEnum, EquipmentSlotEnum, ItemTypeEnum, OrganizationType,
    ProfessionEnum, ResourceSpecificTypeEnum, trainable_professions,
};

use super::facts::{FRENCH, Person};
use super::sheet::resources;
use super::{Go, clock};
use crate::state::resources::GameDataCache;
use crate::ui::text::{self, Key};
use crate::ui::widgets::{PIECES, Piece};

pub const CATEGORIES: [Key; 8] = [
    Key::Matters,
    Key::MatterFamilies,
    Key::Objects,
    Key::Buildings,
    Key::Jobs,
    Key::Skills,
    Key::Organizations,
    Key::World,
];

/// People, or places, shown at most in a block.
const MOST: usize = 6;

/// What a page is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subject {
    Item(i32),
    MatterFamily(i16),
    Building(BuildingTypeEnum),
    Job(ProfessionEnum),
    /// Or a simple gesture.
    Skill(i16),
    SkillFamily(i16),
    Organization(OrganizationType),
    Stat(Stat),
    Need(Need),
    Trait(Trait),
    Stress(StressLevel),
    Topic(Topic),
    Land(BiomeTypeEnum),
}

/// The great rules, in the order of their numbers in `people.json`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    Happiness,
    Stress,
    Fatigue,
    Learning,
    Kinship,
    Ceiling,
    Ageing,
    Quality,
}

pub const STATS: [Stat; 6] = [
    Stat::Vigor,
    Stat::Dexterity,
    Stat::Perception,
    Stat::Mind,
    Stat::Will,
    Stat::Presence,
];
const STRESS: [StressLevel; 4] = [
    StressLevel::Calm,
    StressLevel::Tense,
    StressLevel::Worn,
    StressLevel::Crisis,
];
const TOPICS: [Topic; 8] = [
    Topic::Happiness,
    Topic::Stress,
    Topic::Fatigue,
    Topic::Learning,
    Topic::Kinship,
    Topic::Ceiling,
    Topic::Ageing,
    Topic::Quality,
];

#[derive(PartialEq, Clone)]
pub struct Page {
    pub subject: Subject,
    pub name: String,
    pub kind: String,
    /// Nothing when the database has none.
    pub sentence: Option<String>,
    /// The skills it is about, lit on a small wheel.
    pub wheel: Option<Vec<Piece>>,
    /// What it is, in a few words: a title, a value, where it leads.
    pub facts: Vec<(String, String, Option<Subject>)>,
    pub blocks: Vec<Block>,
}

#[derive(PartialEq, Clone)]
pub struct Block {
    pub title: String,
    pub tiles: Vec<Tile>,
}

#[derive(PartialEq, Clone, Default)]
pub struct Tile {
    pub name: String,
    pub under: String,
    pub face: Option<Handle<Image>>,
    pub go: Option<Go>,
    /// Something the player does not have.
    pub lacks: bool,
}

/// What the player has, for « Dans votre domaine ».
#[derive(Default)]
pub struct Home {
    pub people: Vec<Person>,
    /// What the lord carries: costs are taken from it.
    pub stock: Vec<(i32, i32)>,
    /// The buildings known, and where.
    pub places: Vec<(BuildingTypeEnum, GridCell)>,
    pub rank: Option<OrganizationType>,
}

impl Home {
    fn has(&self, item: i32) -> i32 {
        let found = self.stock.iter().filter(|(id, _)| *id == item);
        found.map(|(_, count)| count).sum()
    }

    fn built(&self, kind: BuildingTypeEnum) -> bool {
        self.places.iter().any(|(built, _)| *built == kind)
    }
}

impl Subject {
    pub fn category(self, game: &GameDataCache) -> usize {
        let page = match self {
            Self::Item(id) if game.get_item(id).is_some_and(is_matter) => Key::Matters,
            Self::Item(_) => Key::Objects,
            Self::MatterFamily(_) => Key::MatterFamilies,
            Self::Building(_) => Key::Buildings,
            Self::Job(_) => Key::Jobs,
            Self::Skill(_) | Self::SkillFamily(_) => Key::Skills,
            Self::Organization(_) => Key::Organizations,
            _ => Key::World,
        };
        CATEGORIES.iter().position(|key| *key == page).unwrap_or(0)
    }

    pub fn name(self, game: &GameDataCache) -> String {
        let named = |kind: &str, id: i32| {
            game.name(kind, id, FRENCH)
                .unwrap_or_else(|| Key::Unknown.into())
        };
        match self {
            Self::Item(id) => game.item_name(id, FRENCH),
            Self::MatterFamily(id) => named("resource_category", id.into()),
            Self::Building(kind) => game.building_type_name(kind.to_id().into(), FRENCH),
            Self::Job(job) => job.to_name_fr().into(),
            Self::Skill(id) => named("skill", id.into()),
            Self::SkillFamily(id) => named("skill_family", id.into()),
            Self::Organization(kind) => text::organization(kind).into(),
            Self::Stat(stat) => text::stat(stat).1.into(),
            Self::Need(need) => named("need", need_id(game, need)),
            Self::Trait(one) => named("trait", trait_id(game, one)),
            Self::Stress(level) => text::stress(level).into(),
            Self::Topic(topic) => named("world", topic as i32 + 1),
            Self::Land(biome) => text::biome(biome).into(),
        }
    }

    fn sentence(self, game: &GameDataCache) -> Option<String> {
        let (kind, id) = match self {
            Self::Job(job) => ("profession", job.to_id().into()),
            Self::Skill(id) => ("skill", id.into()),
            Self::SkillFamily(id) => ("skill_family", id.into()),
            Self::Stat(stat) => ("stat", stat as i32 + 1),
            Self::Need(need) => ("need", need_id(game, need)),
            Self::Stress(level) => ("stress", level as i32 + 1),
            Self::Topic(topic) => ("world", topic as i32 + 1),
            _ => return None,
        };
        game.summary(kind, id, FRENCH)
    }

    /// What it is.
    fn kind(self, game: &GameDataCache) -> String {
        let key = match self {
            Self::Item(id) => {
                return game
                    .get_item(id)
                    .map_or("", |item| text::item_type(item.item_type_id))
                    .into();
            }
            Self::Building(kind) => return text::building_category(kind.category()).into(),
            Self::Organization(kind) => text::organization_category(kind.category()),
            Self::MatterFamily(_) => Key::MatterFamily,
            Self::Job(_) => Key::Trade_,
            Self::Skill(id) if is_gesture(game, id) => Key::SimpleGesture,
            Self::Skill(_) => Key::ASkill,
            Self::SkillFamily(_) => Key::SkillFamily,
            Self::Stat(_) => Key::Statistic,
            Self::Need(_) => Key::ANeed,
            Self::Trait(one) if one.is_affliction() => Key::Affliction,
            Self::Trait(one) if Trait::VIRTUES.contains(&one) => Key::Virtue,
            Self::Trait(_) => Key::Traits,
            Self::Stress(_) => Key::LevelOfStress,
            Self::Topic(_) => Key::GreatRule,
            Self::Land(_) => Key::Land,
        };
        key.into()
    }

    /// A few words under its name, in the list.
    pub fn under(self, game: &GameDataCache) -> String {
        match self {
            Self::Item(id) => game
                .get_item(id)
                .and_then(|item| item.category_id)
                .map(|family| Self::MatterFamily(family).name(game)),
            Self::Job(job) => {
                let main = game.people.trade(job.to_id()).main;
                let skill = main.and_then(|id| game.people.skills.get(&id));
                skill
                    .and_then(|skill| skill.stats.first())
                    .map(|stat| text::stat(*stat).1.into())
            }
            Self::Skill(id) => game
                .people
                .skills
                .get(&id)
                .and_then(|skill| skill.family)
                .map(|family| Self::SkillFamily(family).name(game)),
            _ => None,
        }
        .unwrap_or_else(|| self.kind(game))
    }
}

fn need_id(game: &GameDataCache, need: Need) -> i32 {
    let rule = game.people.needs.iter().find(|rule| rule.need == need);
    rule.map_or(0, |rule| rule.id.into())
}

fn trait_id(game: &GameDataCache, one: Trait) -> i32 {
    game.people.trait_rule(one).map_or(0, |rule| rule.id.into())
}

fn is_gesture(game: &GameDataCache, skill: i16) -> bool {
    game.people.basics().any(|basic| basic.id == skill)
}

fn is_matter(item: &ItemDefinitionNet) -> bool {
    matches!(
        ItemTypeEnum::from_id(item.item_type_id),
        Some(ItemTypeEnum::Resource | ItemTypeEnum::Consumable)
    )
}

fn buildings() -> impl Iterator<Item = BuildingTypeEnum> {
    BuildingTypeEnum::iter()
}

fn jobs() -> impl Iterator<Item = ProfessionEnum> {
    (0..=18).filter_map(ProfessionEnum::from_id)
}

fn lands() -> impl Iterator<Item = BiomeTypeEnum> {
    let all = text::BIOMES.into_iter();
    all.filter(|biome| *biome != BiomeTypeEnum::Undefined)
}

/// Everything that has a page.
pub fn subjects(game: &GameDataCache) -> Vec<Subject> {
    let rules = &game.people;
    let mut all: Vec<Subject> = game
        .items
        .iter()
        .map(|item| Subject::Item(item.id))
        .collect();
    let mut families: Vec<i16> = game
        .items
        .iter()
        .filter_map(|item| item.category_id)
        .collect();
    families.sort();
    families.dedup();
    all.extend(families.into_iter().map(Subject::MatterFamily));
    all.extend(buildings().map(Subject::Building));
    all.extend(jobs().map(Subject::Job));
    let mut families: Vec<i16> = rules
        .skills
        .values()
        .filter_map(|skill| skill.family)
        .collect();
    families.sort();
    families.dedup();
    all.extend(families.into_iter().map(Subject::SkillFamily));
    all.extend(rules.skills.keys().map(|id| Subject::Skill(*id)));
    let organizations = (1..=66).map(OrganizationType::from_id);
    let known = organizations.filter(|kind| *kind != OrganizationType::Unknown);
    all.extend(known.map(Subject::Organization));
    all.extend(STATS.map(Subject::Stat));
    all.extend(rules.needs.iter().map(|rule| Subject::Need(rule.need)));
    all.extend(rules.traits.iter().map(|rule| Subject::Trait(rule.kind)));
    all.extend(STRESS.map(Subject::Stress));
    all.extend(TOPICS.map(Subject::Topic));
    all.extend(lands().map(Subject::Land));
    all
}

/// Writes the blocks of a page.
struct Writer<'a> {
    game: &'a GameDataCache,
    home: &'a Home,
    facts: Vec<(String, String, Option<Subject>)>,
    blocks: Vec<Block>,
    /// Who can, and what there is.
    here: Vec<Tile>,
    lacks: Vec<Tile>,
}

pub fn page(game: &GameDataCache, home: &Home, subject: Subject) -> Page {
    let mut writer = Writer {
        game,
        home,
        facts: vec![],
        blocks: vec![],
        here: vec![],
        lacks: vec![],
    };
    writer.write(subject);
    let (here, lacks) = (writer.here.split_off(0), writer.lacks.split_off(0));
    writer.block(Key::InYourDomain, here);
    writer.block(Key::StillLacks, lacks);
    Page {
        subject,
        name: subject.name(game),
        kind: subject.kind(game),
        sentence: subject.sentence(game),
        wheel: wheel(game, subject),
        facts: writer.facts,
        blocks: writer.blocks,
    }
}

/// The wheel with the skills of the subject lit.
fn wheel(game: &GameDataCache, subject: Subject) -> Option<Vec<Piece>> {
    let rules = &game.people;
    let trade = match subject {
        Subject::Job(job) => rules.trade(job.to_id()),
        _ => default(),
    };
    let links = match subject {
        Subject::Skill(id) => rules.links(id),
        _ => &[],
    };
    let pieces = PIECES.iter().map(|slug| {
        let Some(skill) = rules.by_slug(slug) else {
            return Piece::default();
        };
        let lit = match subject {
            Subject::Job(_) => [trade.main, trade.second].contains(&Some(skill.id)),
            Subject::Skill(id) => skill.base == Some(id),
            Subject::SkillFamily(id) => skill.family == Some(id),
            Subject::Stat(stat) => skill.stats.contains(&stat),
            _ => false,
        };
        let near = links.iter().find(|(id, _)| *id == skill.id);
        Piece {
            level: if lit { TOP_LEVEL as f32 } else { 0.0 },
            link: near.map(|(_, link)| *link),
            chosen: subject == Subject::Skill(skill.id),
            ..default()
        }
    });
    let pieces: Vec<Piece> = pieces.collect();
    let lit = |piece: &Piece| piece.chosen || piece.level > 0.0;
    pieces.iter().any(lit).then_some(pieces)
}

/// "7,5 %"
fn percent(share: f64) -> String {
    format!("{}\u{a0}%", text::decimal(share * 100.0))
}

impl Writer<'_> {
    fn block(&mut self, title: impl Into<String>, tiles: Vec<Tile>) {
        let mut once: Vec<Tile> = vec![];
        for tile in tiles {
            if !once.contains(&tile) {
                once.push(tile);
            }
        }
        if !once.is_empty() {
            self.blocks.push(Block {
                title: title.into(),
                tiles: once,
            });
        }
    }

    fn fact(&mut self, title: impl Into<String>, value: impl Into<String>) {
        self.facts.push((title.into(), value.into(), None));
    }

    fn leads(&mut self, title: Key, to: Subject) {
        let name = to.name(self.game);
        self.facts.push((title.into(), name, Some(to)));
    }

    fn tile(&self, to: Subject, under: impl Into<String>) -> Tile {
        Tile {
            name: to.name(self.game),
            under: under.into(),
            go: Some(Go::Read(to)),
            ..default()
        }
    }

    fn write(&mut self, subject: Subject) {
        match subject {
            Subject::Item(id) => self.item(id),
            Subject::MatterFamily(id) => self.matter_family(id),
            Subject::Building(kind) => self.building(kind),
            Subject::Job(job) => self.job(job),
            Subject::Skill(id) => self.skill(id),
            Subject::SkillFamily(id) => self.skill_family(id),
            Subject::Organization(kind) => self.organization(kind),
            Subject::Stat(stat) => self.stat(stat),
            Subject::Need(need) => self.need(need),
            Subject::Trait(one) => self.one_trait(one),
            Subject::Stress(level) => self.stress(level),
            Subject::Topic(topic) => self.topic(topic),
            Subject::Land(biome) => {
                let gives = self.gives(resources(biome, None));
                self.block(Key::GathersThere, gives);
            }
        }
    }

    // ---------- What things need, and what they are for ----------

    /// "Forge 6"
    fn asks(&self, recipe: &RecipeNet) -> String {
        let Some(skill) = recipe.required_skill_id else {
            return String::new();
        };
        let name = Subject::Skill(skill).name(self.game);
        format!("{name} {}", recipe.required_skill_level)
    }

    /// What recipes make, the easiest first.
    fn makes(&self, wanted: impl Fn(&RecipeNet) -> bool) -> Vec<Tile> {
        let mut recipes: Vec<&RecipeNet> = self.game.recipes.iter().filter(|r| wanted(r)).collect();
        recipes.sort_by_key(|recipe| (recipe.required_skill_level, recipe.id));
        let made = recipes.into_iter();
        made.map(|r| self.tile(Subject::Item(r.result_item_id), self.asks(r)))
            .collect()
    }

    /// What can be gathered with one of these skills.
    fn gathered(&self, skills: &[i16]) -> Vec<Tile> {
        let yields = self.game.harvest_yields.iter();
        let own = yields.filter(|y| y.skill_id.is_some_and(|id| skills.contains(&id)));
        own.map(|y| {
            let skill = y.skill_id.map(|id| Subject::Skill(id).name(self.game));
            self.tile(Subject::Item(y.result_item_id), skill.unwrap_or_default())
        })
        .collect()
    }

    /// What these resources give.
    fn gives(&self, there: &[ResourceSpecificTypeEnum]) -> Vec<Tile> {
        let yields = there.iter().flat_map(|resource| {
            let all = self.game.harvest_yields.iter();
            all.filter(|y| y.resource_specific_type_id == resource.to_id())
        });
        yields
            .map(|y| self.tile(Subject::Item(y.result_item_id), pace(y)))
            .collect()
    }

    /// The trades that have a skill among their own.
    fn trades(&self, skill: i16) -> Vec<Tile> {
        let trades = jobs().map(|job| (job, self.game.people.trade(job.to_id())));
        trades
            .filter_map(|(job, trade)| {
                let under = if trade.main == Some(skill) {
                    Key::MainSkill
                } else if trade.second == Some(skill) {
                    Key::SecondSkill
                } else {
                    return None;
                };
                Some(self.tile(Subject::Job(job), under))
            })
            .collect()
    }

    // ---------- In the domain ----------

    fn person(&self, person: &Person, under: impl Into<String>) -> Tile {
        Tile {
            name: person.first_name.clone(),
            under: under.into(),
            face: Some(person.face.clone()),
            go: Some(Go::Detail(person.id)),
            lacks: false,
        }
    }

    /// Those who know a skill well enough, the strongest first.
    fn able(&self, skill: i16, level: i32) -> Vec<Tile> {
        let name = Subject::Skill(skill).name(self.game);
        let known = |person: &Person| person.state.as_ref().map(|state| state.skill(skill));
        let mut able: Vec<_> = self
            .home
            .people
            .iter()
            .filter_map(|person| Some((person, known(person)?)))
            .filter(|(_, known)| known.level >= level.max(1) as f32)
            .collect();
        able.sort_by(|a, b| b.1.level.total_cmp(&a.1.level));
        let able = able.into_iter().take(MOST);
        able.map(|(person, known)| self.person(person, format!("{name} {}", known.level as i32)))
            .collect()
    }

    /// Someone able, or what is asked for.
    fn someone_able(&mut self, skill: Option<i16>, level: i32) {
        let Some(skill) = skill else {
            return;
        };
        let able = self.able(skill, level);
        // Nobody's state is known before the server has answered.
        let answered = self.home.people.iter().any(|person| person.state.is_some());
        if able.is_empty() && answered {
            let mut tile = self.tile(Subject::Skill(skill), Key::NobodyAtLevel.with(level.max(1)));
            tile.lacks = true;
            self.lacks.push(tile);
        }
        self.here.extend(able);
    }

    fn stock(&self, item: i32) -> Option<Tile> {
        let count = self.home.has(item);
        (count > 0).then(|| Tile {
            under: Key::CarriedByLord.into(),
            go: None,
            name: format!("{} × {count}", Subject::Item(item).name(self.game)),
            ..default()
        })
    }

    /// Someone must have so many of an item.
    fn stock_for(&mut self, item: i32, count: i32) {
        let missing = count - self.home.has(item);
        if missing > 0 {
            let mut tile = self.tile(Subject::Item(item), Key::MissingSoMany.with(missing));
            tile.lacks = true;
            self.lacks.push(tile);
        }
    }

    // ---------- The pages ----------

    fn item(&mut self, id: i32) {
        let game = self.game;
        let Some(item) = game.get_item(id) else {
            return;
        };
        if let Some(family) = item.category_id {
            self.leads(Key::Family, Subject::MatterFamily(family));
        }
        self.fact(
            Key::Weight,
            format!("{} kg", text::decimal(item.weight_kg.into())),
        );
        self.fact(Key::BasePrice, item.base_price.to_string());
        if item.is_perishable && item.decay_per_day > 0.0 {
            let days = (1.0 / item.decay_per_day).round();
            self.fact(Key::KeepsFor, Key::SomeDays.with(days));
        } else {
            self.fact(Key::KeepsFor, Key::ForEver);
        }
        if let Some(slot) = item.equipment_slot_id.and_then(EquipmentSlotEnum::from_id) {
            self.fact(Key::WornAt, text::worn_at(slot));
        }
        self.here.extend(self.stock(id));

        for recipe in game.recipes.iter().filter(|r| r.result_item_id == id) {
            self.recipe(recipe);
        }
        for found in game
            .harvest_yields
            .iter()
            .filter(|y| y.result_item_id == id)
        {
            self.harvest(found);
        }
        let goods = game.people.goods.iter().filter(|good| good.item == id);
        let needs = goods.map(|good| {
            let parts = Key::Parts.with(text::decimal(good.parts));
            self.tile(Subject::Need(good.need), parts)
        });
        self.block(Key::FillsNeed, needs.collect());
        let used = |r: &RecipeNet| r.ingredients.iter().any(|i| i.item_id == id);
        self.block(Key::UsedFor, self.makes(used));
        let builds = buildings().filter_map(|kind| {
            let costs = game.building_costs(kind.to_id().into());
            let cost = costs.iter().find(|cost| cost.item_id == id)?;
            Some(self.tile(Subject::Building(kind), format!("× {}", cost.quantity)))
        });
        self.block(Key::ToBuild, builds.collect());
    }

    fn recipe(&mut self, recipe: &RecipeNet) {
        let needed = recipe.ingredients.iter();
        let mut tiles: Vec<Tile> = needed
            .clone()
            .map(|i| self.tile(Subject::Item(i.item_id), format!("× {}", i.quantity)))
            .collect();
        for i in needed {
            self.stock_for(i.item_id, i.quantity);
        }
        if let Some(kind) = recipe
            .required_building_type_id
            .and_then(BuildingTypeEnum::from_id)
        {
            tiles.push(self.tile(Subject::Building(kind), Key::Place));
            self.place_for(kind);
        }
        if let Some(skill) = recipe.required_skill_id {
            let level = Key::LevelAt.with(recipe.required_skill_level);
            tiles.push(self.tile(Subject::Skill(skill), level));
            tiles.extend(self.trades(skill));
        }
        self.someone_able(recipe.required_skill_id, recipe.required_skill_level);
        let time = clock::duration(recipe.craft_duration_seconds);
        let title = Key::ToMakeSome.with(recipe.result_quantity);
        self.block(title.replacen("{}", &time, 1), tiles);
    }

    fn harvest(&mut self, found: &HarvestYieldNet) {
        let from = |there: &[ResourceSpecificTypeEnum]| {
            let mut ids = there.iter().map(|resource| resource.to_id());
            ids.any(|id| id == found.resource_specific_type_id)
        };
        let places = lands().filter(|biome| from(resources(*biome, None)));
        let mut tiles: Vec<Tile> = places
            .map(|biome| self.tile(Subject::Land(biome), pace(found)))
            .collect();
        let dug = |kind: &BuildingTypeEnum| from(resources(BiomeTypeEnum::Undefined, Some(*kind)));
        tiles.extend(
            buildings()
                .filter(dug)
                .map(|kind| self.tile(Subject::Building(kind), pace(found))),
        );
        // Nobody can gather it yet.
        if tiles.is_empty() {
            return;
        }
        if let Some(skill) = found.skill_id {
            tiles.push(self.tile(Subject::Skill(skill), Key::ASkill));
            tiles.extend(self.trades(skill));
            self.here.extend(self.able(skill, 1));
        }
        self.block(Key::GatheredIn, tiles);
    }

    fn place_for(&mut self, kind: BuildingTypeEnum) {
        if self.home.built(kind) {
            let places = self.places(kind);
            self.here.extend(places.into_iter().take(1));
        } else {
            let mut tile = self.tile(Subject::Building(kind), Key::NotBuilt);
            tile.lacks = true;
            self.lacks.push(tile);
        }
    }

    /// Where a building stands.
    fn places(&self, kind: BuildingTypeEnum) -> Vec<Tile> {
        let all = self.home.places.iter().filter(|(built, _)| *built == kind);
        all.take(MOST)
            .map(|(_, cell)| Tile {
                name: Subject::Building(kind).name(self.game),
                under: Key::GoThere.into(),
                go: Some(Go::Cell(*cell)),
                ..default()
            })
            .collect()
    }

    fn matter_family(&mut self, id: i16) {
        let items = self.game.items.iter().filter(|i| i.category_id == Some(id));
        let tiles = items.clone().map(|item| {
            let kind = text::item_type(item.item_type_id);
            self.tile(Subject::Item(item.id), kind)
        });
        let stock = items.filter_map(|item| self.stock(item.id)).collect();
        self.block(Key::ItsMembers, tiles.collect());
        self.here = stock;
    }

    fn building(&mut self, kind: BuildingTypeEnum) {
        let game = self.game;
        match game.building_type(kind).filter(|kind| kind.buildable) {
            Some(kind) => {
                let time = clock::duration(kind.construction_duration_seconds);
                self.fact(Key::BuildTime, time);
            }
            None => self.fact(Key::CanBeBuilt, Key::NotYet),
        }
        if kind.housing_capacity() > 0 {
            self.fact(Key::Beds, kind.housing_capacity().to_string());
        }
        if kind.production_lines() > 0 {
            self.fact(Key::Lines, kind.production_lines().to_string());
        }
        let costs = game.building_costs(kind.to_id().into());
        let materials = costs
            .iter()
            .map(|c| self.tile(Subject::Item(c.item_id), format!("× {}", c.quantity)));
        self.block(Key::Materials, materials.collect());
        let id = kind.to_id();
        self.block(
            Key::MakesThere,
            self.makes(|r| r.required_building_type_id == Some(id)),
        );
        let gives = self.gives(resources(BiomeTypeEnum::Undefined, Some(kind)));
        self.block(Key::GathersThere, gives);
        let needs = [Need::Faith, Need::Care, Need::Leisure];
        let mut brings: Vec<Tile> = needs
            .into_iter()
            .zip(comforts(kind))
            .filter(|(_, worth)| *worth > 0.0)
            .map(|(need, worth)| self.tile(Subject::Need(need), Key::FilledTo.with(percent(worth))))
            .collect();
        if soothes(kind) {
            let faster = Key::FallsFaster.with(text::decimal(SOOTHING));
            brings.push(self.tile(Subject::Topic(Topic::Stress), faster));
        }
        self.block(Key::Brings, brings);
        self.here = self.places(kind);
        for cost in costs {
            self.stock_for(cost.item_id, cost.quantity);
        }
    }

    /// The statistics a skill rests on, the one that counts most first.
    fn rests_on(&mut self, skill: i16) {
        let stats = self.game.people.skills.get(&skill);
        let stats = stats.map_or(vec![], |skill| skill.stats.clone());
        for (i, stat) in stats.into_iter().enumerate() {
            let title = if i == 0 { Key::RestsOn } else { Key::ThenOn };
            self.leads(title, Subject::Stat(stat));
        }
    }

    fn job(&mut self, job: ProfessionEnum) {
        let trade = self.game.people.trade(job.to_id());
        if let Some(main) = trade.main {
            self.rests_on(main);
        }
        let own: Vec<i16> = [trade.main, trade.second].into_iter().flatten().collect();
        let skills = own.iter().map(|id| {
            let main = trade.main == Some(*id);
            let under = if main {
                Key::MainSkill
            } else {
                Key::SecondSkill
            };
            self.tile(Subject::Skill(*id), under)
        });
        self.block(Key::ItsSkills, skills.collect());
        let mut makes = self.makes(|r| r.required_skill_id.is_some_and(|id| own.contains(&id)));
        makes.extend(self.gathered(&own));
        self.block(Key::CanMake, makes);
        let next = trainable_professions(&job).into_iter();
        let next = next.map(|to| self.tile(Subject::Job(to), Subject::Job(to).under(self.game)));
        self.block(Key::LeadsTo, next.collect());
        let before = jobs().filter(|from| trainable_professions(from).contains(&job));
        let before =
            before.map(|from| self.tile(Subject::Job(from), Subject::Job(from).under(self.game)));
        self.block(Key::ComesFrom, before.collect());
        let level = |person: &Person| {
            let state = person.state.as_ref()?;
            Some(state.skill(trade.main?).level as i32)
        };
        let mut doing: Vec<&Person> = self.home.people.iter().filter(|p| p.job == job).collect();
        doing.sort_by_key(|person| std::cmp::Reverse(level(person)));
        let doing = doing.into_iter().take(MOST).map(|person| {
            let words = level(person).map(|level| Key::LevelAt.with(level));
            self.person(person, words.unwrap_or_else(|| person.place.clone()))
        });
        self.here = doing.collect();
    }

    fn skill(&mut self, id: i16) {
        let rules = &self.game.people;
        let Some(skill) = rules.skills.get(&id) else {
            return;
        };
        if let Some(family) = skill.family {
            self.leads(Key::Family, Subject::SkillFamily(family));
        }
        self.rests_on(id);
        if let Some(base) = skill.base {
            self.leads(Key::StartsFrom, Subject::Skill(base));
        }
        let mut next: Vec<_> = rules
            .skills
            .values()
            .filter(|s| s.base == Some(id))
            .collect();
        next.sort_by_key(|skill| skill.id);
        let next = next.into_iter().map(|skill| Subject::Skill(skill.id));
        let next = next.map(|to| self.tile(to, to.under(self.game)));
        self.block(Key::LeadsTo, next.collect());
        let mut allows = self.makes(|r| r.required_skill_id == Some(id));
        allows.extend(self.gathered(&[id]));
        self.block(Key::MakesPossible, allows);
        let mut near = rules.links(id).to_vec();
        near.sort_by(|a, b| b.1.share().total_cmp(&a.1.share()).then(a.0.cmp(&b.0)));
        let near = near
            .into_iter()
            .map(|(to, link)| self.tile(Subject::Skill(to), Key::LinkOf.with(text::link(link))));
        self.block(Key::Neighbours, near.collect());
        self.block(Key::Jobs, self.trades(id));
        self.here = self.able(id, 1);
    }

    fn skill_family(&mut self, id: i16) {
        let skills = self.game.people.skills.values();
        let mut own: Vec<i16> = skills
            .filter(|s| s.family == Some(id))
            .map(|s| s.id)
            .collect();
        own.sort();
        let tiles = own.iter().map(|id| {
            let stat = self.game.people.skills[id].stats.first();
            let under = stat.map_or("", |stat| text::stat(*stat).1.fr());
            self.tile(Subject::Skill(*id), under)
        });
        self.block(Key::Skills, tiles.collect());
        let mut here: Vec<Tile> = own
            .iter()
            .flat_map(|id| self.able(*id, 1).into_iter().take(1))
            .collect();
        here.truncate(MOST);
        self.here = here;
    }

    fn organization(&mut self, kind: OrganizationType) {
        // Only the settlements have people to please.
        let rank = Rank::ALL.iter().position(|rank| rank.organization() == kind).map_or(-1, |rank| rank as i16);
        let needs = &self.game.people.needs;
        let asked = needs.iter().filter(|rule| rule.expected_from == rank);
        let asked = asked.map(|rule| {
            let weight = Key::PartOfHappiness.with(percent(rule.weight / total(self.game)));
            self.tile(Subject::Need(rule.need), weight)
        });
        self.block(Key::ExpectedThere, asked.collect());
        if self.home.rank == Some(kind) {
            self.here.push(Tile {
                name: Key::ItIsYours.into(),
                go: Some(Go::Screen(crate::states::GameView::Domain)),
                ..default()
            });
        }
    }

    fn stat(&mut self, stat: Stat) {
        let rules = &self.game.people;
        let mut asking: Vec<(usize, i16)> = rules
            .skills
            .values()
            .filter_map(|skill| Some((skill.stats.iter().position(|s| *s == stat)?, skill.id)))
            .collect();
        asking.sort();
        let skills = asking.into_iter().map(|(place, id)| {
            let under = if place == 0 {
                Key::CountsMost
            } else {
                Key::CountsToo
            };
            self.tile(Subject::Skill(id), under)
        });
        self.block(Key::Skills, skills.collect());
        let resting = jobs().filter(|job| {
            let main = rules.trade(job.to_id()).main;
            let skill = main.and_then(|id| rules.skills.get(&id));
            skill.is_some_and(|skill| skill.stats.contains(&stat))
        });
        let trades = resting.map(|job| self.tile(Subject::Job(job), Key::Trade_));
        self.block(Key::Jobs, trades.collect());
        let value = |person: &Person| person.state.as_ref().map(|state| state.stats.get(stat));
        let mut best: Vec<_> = self
            .home
            .people
            .iter()
            .filter_map(|person| Some((value(person)?, person)))
            .collect();
        best.sort_by_key(|(value, _)| std::cmp::Reverse(*value));
        let best = best.into_iter().take(MOST);
        self.here = best
            .map(|(value, person)| self.person(person, value.to_string()))
            .collect();
    }

    fn need(&mut self, need: Need) {
        let game = self.game;
        let Some(rule) = game.people.needs.iter().find(|rule| rule.need == need) else {
            return;
        };
        self.fact(Key::CountsFor, percent(rule.weight / total(game)));
        let from = Rank::ALL[rule.expected_from as usize].organization();
        self.leads(Key::ExpectedFrom, Subject::Organization(from));
        let goods = game.people.goods.iter().filter(|good| good.need == need);
        let filled = goods.clone().map(|good| {
            let parts = Key::Parts.with(text::decimal(good.parts));
            self.tile(Subject::Item(good.item), parts)
        });
        self.block(Key::FilledBy, filled.collect());
        let place = [Need::Faith, Need::Care, Need::Leisure];
        if let Some(i) = place.iter().position(|one| *one == need) {
            let places = buildings().map(|kind| (kind, comforts(kind)[i]));
            let places = places.filter(|(_, worth)| *worth > 0.0);
            let places = places.map(|(kind, worth)| {
                self.tile(Subject::Building(kind), Key::FilledTo.with(percent(worth)))
            });
            self.block(Key::Buildings, places.collect());
        }
        let heals = game
            .people
            .traits
            .iter()
            .filter(|one| one.cure == Some(need));
        let heals = heals.map(|one| self.tile(Subject::Trait(one.kind), Key::Affliction));
        self.block(Key::Heals, heals.collect());
        let mut here: Vec<Tile> = goods.filter_map(|good| self.stock(good.item)).collect();
        let lacking = self.home.people.iter().filter(|person| {
            let state = person.state.as_ref();
            state.is_some_and(|state| state.lacks.contains(&need))
        });
        let lacking = lacking.take(MOST);
        here.extend(lacking.map(|person| self.person(person, Key::LacksIt)));
        self.here = here;
    }

    fn one_trait(&mut self, one: Trait) {
        let effects = one.effects();
        let tiles = effects.iter().map(|(effect, value)| Tile {
            name: text::effect(*effect, *value),
            ..default()
        });
        let mut tiles: Vec<Tile> = tiles.collect();
        if tiles.is_empty() {
            tiles.push(Tile {
                name: Key::NothingYet.into(),
                ..default()
            });
        }
        self.block(Key::WhatItChanges, tiles);
        if let Some(cure) = self.game.people.trait_rule(one).and_then(|rule| rule.cure) {
            let (longest, shortest) = CURE_DAYS;
            let days = Key::FromToDays.with(shortest);
            let days = days.replacen("{}", &longest.to_string(), 1);
            self.block(Key::CuredBy, vec![self.tile(Subject::Need(cure), days)]);
        }
        let having = self.home.people.iter().filter(|person| {
            let state = person.state.as_ref();
            state.is_some_and(|state| state.traits.iter().any(|(_, other)| *other == one))
        });
        self.here = having
            .take(MOST)
            .map(|person| self.person(person, person.job_name()))
            .collect();
    }

    fn stress(&mut self, level: StressLevel) {
        self.fact(Key::StartsAt, starts_at(level).to_string());
        self.fact(Key::WorkSpeed, percent(level.speed()));
        self.fact(Key::ChanceOfRefusal, percent(level.refusal(default())));
        self.block(
            Key::ToKnowMore,
            vec![self.tile(Subject::Topic(Topic::Stress), Key::GreatRule)],
        );
        let feeling = self.home.people.iter().filter_map(|person| {
            let state = person.state.as_ref().filter(|state| state.level == level)?;
            Some(self.person(person, state.stress.value.to_string()))
        });
        self.here = feeling.take(MOST).collect();
    }

    fn topic(&mut self, topic: Topic) {
        let rules = &self.game.people;
        let days = |days: f64| Key::SomeDays.with(text::decimal(days));
        match topic {
            Topic::Happiness => {
                self.fact(Key::WalksADay, percent(HAPPINESS_PER_DAY));
                self.fact(Key::MostOnEmptyBelly, text::decimal(EMPTY_BELLY.0));
                self.fact(Key::LeavesUnder, text::decimal(MISERABLE));
                self.fact(Key::LeavesAfter, days(LEAVE_AFTER_DAYS));
                let mut needs = rules.needs.clone();
                needs.sort_by(|a, b| b.weight.total_cmp(&a.weight));
                let needs = needs.iter().map(|rule| {
                    self.tile(
                        Subject::Need(rule.need),
                        percent(rule.weight / total(self.game)),
                    )
                });
                self.block(Key::Needs, needs.collect());
            }
            Topic::Stress => {
                self.fact(Key::AnHourOfWork, format!("+{}", hundredths(STRESSING)));
                self.fact(Key::AnHourOfRest, format!("−{}", hundredths(CALMING)));
                let levels = STRESS.map(|level| {
                    let from = Key::FromStress.with(starts_at(level));
                    self.tile(Subject::Stress(level), from)
                });
                self.block(Key::ItsLevels, levels.to_vec());
                let faster = Key::FallsFaster.with(text::decimal(SOOTHING));
                let places = buildings().filter(|kind| soothes(*kind));
                let places = places.map(|kind| self.tile(Subject::Building(kind), faster.clone()));
                self.block(Key::Soothing, places.collect());
            }
            Topic::Fatigue => {
                self.fact(Key::AnHourOfWork, format!("+{}", text::decimal(TIRING)));
                self.fact(Key::AnHourOfRest, format!("−{}", text::decimal(RECOVERY)));
                self.fact(Key::RestsAt, text::decimal(REST_FROM.0));
                self.fact(Key::StartsAgainAt, text::decimal(REST_UNTIL.0));
            }
            Topic::Learning => {
                for level in [5.0, COMPANION, MASTER, TOP_LEVEL] {
                    let hours = Key::SomeHours.with(text::number(hours_for(level).round() as i64));
                    let title = Key::LevelAt.with(level);
                    self.facts.push((title, hours, None));
                }
                self.fact(Key::MasterAdds, format!("+{}", percent(MASTER_BONUS)));
                self.fact(Key::SecondSkillAt, percent(SECOND_SKILL));
                self.fact(Key::OutsideAt, percent(OUTSIDE_TRADE));
            }
            Topic::Kinship => {
                for link in [Link::Strong, Link::Medium, Link::Weak] {
                    let title = Key::LinkOf.with(text::link(link));
                    self.facts.push((title, percent(link.share()), None));
                }
                self.fact(Key::SimpleGesture, percent(BASIC_SHARE));
            }
            Topic::Ceiling => {
                let skill = rules.skills.values().next();
                let reach = |value: i32| skill.map_or(0.0, |skill| cap(skill, &Stats::all(value)));
                let (least, most) = (
                    Stats::at_birth(|| 0.0).vigor,
                    Stats::at_birth(|| 0.999).vigor,
                );
                self.fact(Key::LeastGifted, Key::LevelAt.with(reach(least)));
                self.fact(Key::MostGifted, Key::LevelAt.with(reach(most)));
            }
            Topic::Ageing => {
                self.fact(Key::AYearOfLife, days(DAYS_PER_YEAR));
                for (stat, (from, every)) in [
                    (Stat::Vigor, VIGOR_DECLINE),
                    (Stat::Dexterity, DEXTERITY_DECLINE),
                ] {
                    let words = Key::LosesAPoint.with(every);
                    let words = words.replacen("{}", &from.to_string(), 1);
                    self.facts.push((text::stat(stat).1.into(), words, None));
                }
                self.fact(Key::Mind, Key::GainsAPoint.with(WISE_AGE));
                let ages = |(from, to): (f64, f64)| {
                    Key::BetweenAges.with(from).replacen("{}", &to.to_string(), 1)
                };
                self.fact(Key::ComesOfAge, Key::AtAge.with(ADULT_AGE));
                self.fact(Key::FormsACouple, ages(COUPLE_AGES));
                self.fact(Key::MotherOf, ages(MOTHER_AGES));
                self.fact(Key::ChildrenOfACouple, Key::AtMost.with(MOST_CHILDREN));
                self.fact(Key::NaturalDeath, Key::FromAge.with(DEATH_FROM));
            }
            Topic::Quality => {
                const ABOVE: f64 = 5.0;
                let made = |above: f64| {
                    let quality =
                        Making::new(COMPANION + above, COMPANION).quality(default(), 0.5);
                    text::decimal(quality.unwrap_or(0.0).round())
                };
                self.fact(Key::JustGoodEnough, made(0.0));
                self.fact(Key::SoManyAbove.with(ABOVE), made(ABOVE));
                self.fact(Key::MasterworkFrom, text::decimal(WEAR.quality.masterwork_from));
                self.fact(Key::SpeedBareHanded, percent(NO_TOOL));
            }
        }
        if topic == Topic::Ageing || topic == Topic::Ceiling {
            let stats = STATS.map(|stat| self.tile(Subject::Stat(stat), Key::Statistic));
            self.block(Key::Statistics, stats.to_vec());
        }
    }
}

/// "× 3 en 10 min"
fn pace(found: &HarvestYieldNet) -> String {
    let time = clock::duration(found.duration_seconds);
    Key::SomeIn
        .with(found.base_quantity)
        .replacen("{}", &time, 1)
}

/// The weights of all the needs.
fn total(game: &GameDataCache) -> f64 {
    game.people.needs.iter().map(|rule| rule.weight).sum()
}

/// The stress from which someone is there.
fn starts_at(level: StressLevel) -> i32 {
    let at = |stress: &i32| StressLevel::of(f64::from(*stress)) == level;
    (0..=100).find(at).unwrap_or(0)
}

fn hundredths(n: f64) -> String {
    let words = format!("{n:.2}").replace('.', ",");
    words.trim_end_matches('0').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::sample;

    /// The pages a page leads to, by its facts and its blocks.
    fn leads(page: &Page) -> Vec<Subject> {
        let tiles = page.blocks.iter().flat_map(|block| &block.tiles);
        let tiles = tiles
            .filter(|tile| !tile.lacks)
            .filter_map(|tile| match tile.go {
                Some(Go::Read(to)) => Some(to),
                _ => None,
            });
        page.facts
            .iter()
            .filter_map(|fact| fact.2)
            .chain(tiles)
            .collect()
    }

    #[test]
    fn every_link_goes_both_ways() {
        let (game, home) = (sample::game(), Home::default());
        let all = subjects(&game);
        for from in &all {
            for to in leads(&page(&game, &home, *from)) {
                assert!(
                    all.contains(&to),
                    "{from:?} leads to {to:?}, that has no page"
                );
                // The great rules are read from many pages.
                if to == Subject::Topic(Topic::Stress) || matches!(from, Subject::Topic(_)) {
                    continue;
                }
                let back = leads(&page(&game, &home, to));
                assert!(back.contains(from), "{to:?} does not lead back to {from:?}");
            }
        }
    }

    #[test]
    fn everything_has_a_name_and_the_sentences_are_there() {
        let (game, home) = (sample::game(), Home::default());
        let pages: Vec<Page> = subjects(&game)
            .into_iter()
            .map(|one| page(&game, &home, one))
            .collect();
        for page in &pages {
            assert!(
                !page.name.is_empty() && page.name != Key::Unknown.fr(),
                "{:?}",
                page.subject
            );
            assert!(!page.kind.is_empty(), "{:?}", page.subject);
        }
        assert_eq!(
            pages.iter().filter(|page| page.sentence.is_some()).count(),
            86
        );
        assert!(
            (0..CATEGORIES.len())
                .all(|i| pages.iter().any(|page| page.subject.category(&game) == i))
        );
    }

    #[test]
    fn a_recipe_changes_its_page() {
        let mut game = sample::game();
        let recipe = game
            .recipes
            .iter()
            .position(|r| r.ingredients.len() > 1)
            .unwrap();
        let item = Subject::Item(game.recipes[recipe].result_item_id);
        let before = page(&game, &Home::default(), item);
        game.recipes[recipe].ingredients[0].quantity += 1;
        assert!(before != page(&game, &Home::default(), item));
    }

    #[test]
    fn what_lacks_is_told() {
        let game = sample::game();
        let recipe = game
            .recipes
            .iter()
            .find(|r| r.required_building_type_id.is_some())
            .unwrap();
        let subject = Subject::Item(recipe.result_item_id);
        let lacks = |home: &Home| {
            let page = page(&game, home, subject);
            page.blocks
                .iter()
                .flat_map(|b| &b.tiles)
                .filter(|tile| tile.lacks)
                .count()
        };
        // Each ingredient, and the building.
        assert_eq!(lacks(&Home::default()), recipe.ingredients.len() + 1);
        let kind = BuildingTypeEnum::from_id(recipe.required_building_type_id.unwrap()).unwrap();
        let rich = Home {
            stock: recipe
                .ingredients
                .iter()
                .map(|i| (i.item_id, i.quantity))
                .collect(),
            places: vec![(kind, GridCell { q: 0, r: 0 })],
            ..default()
        };
        assert_eq!(lacks(&rich), 0);
    }
}
