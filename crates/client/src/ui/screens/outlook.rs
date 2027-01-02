//! How people are and what an order would give, as the server says, in the words of the interface.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use lightyear::prelude::{MessageReceiver, MessageSender};
use shared::grid::{GridCell, GridConfig};
use shared::people::{Catalogue, Cause, Explained, Need, Stats, StressLevel, Trait, Why};
use shared::protocol::channels::ReliableGameChannel;
use shared::combat::{COMBAT, Severity};
use shared::protocol::combat::{Stance, WoundState};
use shared::protocol::people::*;

use super::facts::Facts;
use super::orders::{Order, chunk_of, workers};
use super::sheet::Page;
use super::{Group, Nav, clock, people};
use crate::grid::resources::SelectedHexes;
use crate::state::resources::GameDataCache;
use crate::states::{GameView, Overlay};
use crate::ui::resources::{CellState, UnitSelectionState};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::{PIECES, Piece, Tooltip};

/// The language of the names sent by the server.
const FRENCH: i16 = 1;
/// Seconds before what is on screen is asked again.
const FRESH: f32 = 20.0;

/// The last answers of the server.
#[derive(Resource, Default)]
pub struct Outlook {
    pub people: HashMap<u64, Arc<State>>,
    pub domain: Option<DomainState>,
    /// The people of the domain, children too, and their dead.
    pub families: Vec<Kin>,
    pub forecast: Option<ForecastMsg>,
}

/// A number and what the player reads when they point at it.
#[derive(Clone, PartialEq, Default)]
pub struct Told {
    pub value: i32,
    pub why: String,
}

/// How someone is.
#[derive(Clone, PartialEq)]
pub struct State {
    pub age: i32,
    /// What life alone taught them.
    pub experience: i32,
    pub stats: Stats,
    pub skills: Vec<SkillState>,
    /// The one of their trade, or else the best.
    pub at_skill: i16,
    pub best: SkillState,
    pub traits: Vec<(String, Trait)>,
    pub needs: Vec<(Need, f32)>,
    pub lacks: Vec<Need>,
    pub happiness: Told,
    pub stress: Told,
    pub level: StressLevel,
    pub speed: Told,
    /// 100 for someone rested.
    pub energy: i32,
    pub tired: bool,
    /// When, and what.
    pub story: Vec<(String, String)>,
    pub wound: Option<Wound>,
    pub stance: Stance,
}

/// A wound, in words.
#[derive(Clone, PartialEq)]
pub struct Wound {
    pub severity: Severity,
    pub name: String,
    /// From when it heals to whom cares for it.
    pub more: String,
}

impl State {
    pub fn read(from: &PersonState, game: &GameDataCache) -> Self {
        let rounded = |state: &SkillState| SkillState {
            level: (state.level * 10.0).floor() / 10.0,
            ..*state
        };
        // The simple gestures come after the skills of the wheel, even at the same level.
        let is_skill = |state: &&SkillState| {
            game.people
                .skills
                .get(&state.skill)
                .is_some_and(|skill| skill.family.is_some())
        };
        let level = |state: &SkillState| if is_skill(&state) { state.level } else { 0.0 };
        // The first of equals, as on the sheet of a person.
        let best = from
            .skills
            .iter()
            .rev()
            .max_by(|a, b| level(a).total_cmp(&level(b)));
        let empty = SkillState {
            skill: 0,
            level: 0.0,
            cap: 0.0,
        };
        let mut happiness = told(Key::Happiness, &from.happiness, "", game);
        if let Some(aimed) = from.aimed {
            let heading = Key::GoesTo.with(aimed.round());
            happiness.why = format!("{heading}\n{}", happiness.why);
        }
        let day = if from.works {
            Key::DayAtWork
        } else {
            Key::DayAtRest
        };
        Self {
            age: from.age as i32,
            experience: shared::people::global_level(from.age) as i32,
            stats: from.stats,
            skills: from.skills.iter().map(rounded).collect(),
            at_skill: from.at_skill,
            best: best.map_or(empty, rounded),
            traits: from
                .traits
                .iter()
                .map(|one| (name_of(Why::Trait(*one), game), *one))
                .collect(),
            needs: from
                .needs
                .iter()
                .map(|(need, had)| (*need, (had * 20.0).round() as f32 / 20.0))
                .collect(),
            lacks: from.lacks.clone(),
            happiness,
            stress: told(day, &from.stress, "", game),
            level: StressLevel::of(from.stress.value),
            speed: told(Key::OfACraftsman, &from.speed, "\u{a0}%", game),
            energy: (100.0 - from.fatigue).round() as i32,
            tired: from.fatigue >= shared::people::settings::REST_FROM.0,
            story: from
                .story
                .iter()
                .map(|one| (clock::date(one.at), happened(one, game)))
                .collect(),
            wound: from.wound.as_ref().map(wound),
            stance: from.stance,
        }
    }

    /// The skill of their trade; what they know best for a trade that has none on the wheel.
    pub fn on_wheel(&self, rules: &Catalogue) -> i16 {
        let trade = rules
            .skills
            .get(&self.at_skill)
            .filter(|skill| skill.family.is_some());
        trade.map_or(self.best.skill, |skill| skill.id)
    }

    pub fn skill(&self, id: i16) -> SkillState {
        let none = SkillState {
            skill: id,
            level: 0.0,
            cap: 0.0,
        };
        self.skills
            .iter()
            .find(|state| state.skill == id)
            .copied()
            .unwrap_or(none)
    }
}

/// The words under a number: a title, then one cause on each line.
pub fn told(title: Key, from: &Explained, unit: &str, game: &GameDataCache) -> Told {
    let line = |cause: &Cause| {
        let sign = if cause.value < 0.0 { "−" } else { "+" };
        format!(
            "{sign}{:.0}{unit}  {}",
            cause.value.abs(),
            name_of(cause.why, game)
        )
    };
    let lines: Vec<String> = from.causes.iter().map(line).collect();
    let lines = if lines.is_empty() {
        Key::NothingWeighs.into()
    } else {
        lines.join("\n")
    };
    Told {
        value: from.value.round() as i32,
        why: format!("{}\n{lines}", title.fr()),
    }
}

fn name_of(why: Why, game: &GameDataCache) -> String {
    let name = |kind: &str, id: Option<i16>| {
        id.and_then(|id| game.name(kind, id.into(), FRENCH))
            .unwrap_or_else(|| Key::Unknown.into())
    };
    match why {
        Why::Need(need) => {
            let rule = game.people.needs.iter().find(|rule| rule.need == need);
            name("need", rule.map(|rule| rule.id))
        }
        Why::Trait(one) => name("trait", game.people.trait_rule(one).map(|rule| rule.id)),
        _ => text::why(why).into(),
    }
}

fn wound(from: &WoundState) -> Wound {
    let name = match from.severity {
        Severity::None => Key::NotWounded,
        Severity::Light => Key::WoundLight,
        Severity::Medium => Key::WoundMedium,
        Severity::Severe => Key::WoundSevere,
    };
    let left = match from.heals_in {
        left if left >= 86_400 => Key::InDays.with(left.div_ceil(86_400)),
        left if left >= 3600 => Key::AtHour.with(left.div_ceil(3600)),
        left => Key::InMinutes.with(left.div_ceil(60)),
    };
    let mut more = Key::HealsIn.with(left);
    if let Some(healer) = &from.healer {
        more = format!("{more}. {}", Key::CaredBy.with(healer));
    }
    Wound { severity: from.severity, name: name.into(), more }
}

fn happened(memory: &Memory, game: &GameDataCache) -> String {
    let mark = |one: Trait| name_of(Why::Trait(one), game);
    match &memory.event {
        LifeEvent::Arrival => Key::Arrived.into(),
        LifeEvent::Trade(trade) => Key::TookUp.with(trade.to_name_fr()),
        LifeEvent::Masterpiece { item, quality } => {
            let item = game.item_name(*item, FRENCH);
            format!("{}, {quality:.0}", Key::Masterpiece.with(item))
        }
        LifeEvent::Crisis(one) => Key::Broke.with(mark(*one)),
        LifeEvent::Cured(one) => Key::Healed.with(mark(*one)),
        LifeEvent::Birth => Key::BornHere.into(),
        LifeEvent::Grown => Key::CameOfAge.into(),
        LifeEvent::Couple(name) => Key::CoupleWith.with(name),
        LifeEvent::Child(name) => Key::HadAChild.with(name),
        LifeEvent::Grief(name) => Key::Mourned.with(name),
        LifeEvent::Fight { foe, count, won, wound } => {
            let foe = COMBAT.foe(foe).map_or_else(|| Key::Unknown.into(), |foe| foe.name_fr.to_lowercase());
            let foes = if *count > 1 { format!("{count} {foe}{}", if foe.ends_with('s') { "" } else { "s" }) } else { foe };
            with_wound(if *won { Key::BeatBeasts } else { Key::LostToBeasts }.with(foes), *wound)
        }
        LifeEvent::Battle { against, won, wound } => {
            with_wound(if *won { Key::WonABattle } else { Key::FoughtABattle }.with(against), *wound)
        }
        LifeEvent::Duel { rival, won, wound } => {
            with_wound(if *won { Key::WonADuel } else { Key::LostADuel }.with(rival), *wound)
        }
    }
}

fn with_wound(end: String, wound: Severity) -> String {
    match wound {
        Severity::None => end,
        _ => format!("{end}, {} {}", Key::WoundWeighs.fr().to_lowercase(), wound.rule().name_fr.to_lowercase()),
    }
}

pub(super) fn receive(
    mut people: Query<&mut MessageReceiver<PeopleMsg>>,
    mut forecasts: Query<&mut MessageReceiver<ForecastMsg>>,
    game: Res<GameDataCache>,
    mut outlook: ResMut<Outlook>,
) {
    for msg in people
        .iter_mut()
        .flat_map(|mut receiver| receiver.receive().collect::<Vec<_>>())
    {
        for one in &msg.people {
            outlook
                .people
                .insert(one.unit_id, Arc::new(State::read(one, &game)));
        }
        if msg.domain.is_some() {
            outlook.domain = msg.domain;
            outlook.families = msg.families;
        }
    }
    for msg in forecasts
        .iter_mut()
        .flat_map(|mut receiver| receiver.receive().collect::<Vec<_>>())
    {
        outlook.forecast = Some(msg);
    }
}

/// The order looked at, if there is one.
fn looked_at(
    view: GameView,
    nav: &Nav,
    facts: &Facts,
    grid: &GridConfig,
    cell: Option<GridCell>,
    chosen: &UnitSelectionState,
) -> Option<RequestForecastMsg> {
    if view == GameView::People && nav.at(Group::People) == people::TRAINING {
        let everyone = facts.people();
        let one = everyone
            .iter()
            .find(|p| Some(p.id) == chosen.primary())
            .or(everyone.first())?;
        let trades = people::trades(one.job).0;
        let trade = trades[nav.at(Group::Trade).min(trades.len() - 1)];
        return Some(RequestForecastMsg {
            chunk_id: chunk_of(grid, &one.cell),
            cell: one.cell,
            order: WorkOrder::Train(trade),
            unit_ids: vec![one.id],
        });
    }
    let (Page::Work(order), Some(cell)) = (nav.page, cell) else {
        return None;
    };
    Some(RequestForecastMsg {
        chunk_id: chunk_of(grid, &cell),
        cell,
        order: order.work(nav)?,
        unit_ids: workers(facts, chosen.selected_ids(), &cell),
    })
}

impl Order {
    /// The order as the server knows it, when it is a work.
    pub fn work(self, nav: &Nav) -> Option<WorkOrder> {
        Some(match self {
            Self::Craft(recipe) => WorkOrder::Craft {
                recipe,
                quantity: 1,
                pace: nav.pace(),
                least: nav.least(),
            },
            Self::Gather(resource) => WorkOrder::Harvest(resource),
            Self::Train(trade) => WorkOrder::Train(trade),
            Self::Tend => WorkOrder::Tend,
            _ => return None,
        })
    }
}

/// What was asked last, and when.
#[derive(Default)]
pub(super) struct Asked {
    people: Option<(Vec<u64>, f32)>,
    forecast: Option<(RequestForecastMsg, f32)>,
    /// When everyone was last asked for.
    domain: f32,
}

/// Seconds between two looks at the whole domain, while no screen shows it.
const OUT_OF_SIGHT: f32 = 60.0;

/// Ask what the screen is about to show, and again from time to time while it does.
pub(super) fn ask(
    time: Res<Time>,
    view: Res<bevy::prelude::State<GameView>>,
    overlay: Res<bevy::prelude::State<Overlay>>,
    nav: Res<Nav>,
    facts: Facts,
    grid: Res<GridConfig>,
    selected: Res<SelectedHexes>,
    inside: Res<CellState>,
    chosen: Res<UnitSelectionState>,
    mut people: Query<&mut MessageSender<RequestPeopleMsg>>,
    mut forecasts: Query<&mut MessageSender<RequestForecastMsg>>,
    mut asked: Local<Asked>,
) {
    let now = time.elapsed_secs();
    // Nobody named: everyone.
    let who = match view.get() {
        // The reserves, in the header.
        _ if facts.player.organization.is_some()
            && (asked.domain == 0.0 || now - asked.domain > OUT_OF_SIGHT) =>
        {
            Some(vec![])
        }
        GameView::People | GameView::Encyclopedia => Some(vec![]),
        GameView::Map | GameView::Cell if *overlay.get() == Overlay::None => {
            chosen.primary().map(|id| vec![id])
        }
        // The forecast of the fields depends on the farmers.
        GameView::Map if *overlay.get() == Overlay::Works && nav.paints_fields() => Some(vec![]),
        _ => None,
    };
    let fresh = |at: f32| now - at < FRESH;
    if let Some(unit_ids) = &who
        && !asked
            .people
            .as_ref()
            .is_some_and(|(before, at)| before == unit_ids && fresh(*at))
        && let Some(mut sender) = people.iter_mut().next()
    {
        sender.send::<ReliableGameChannel>(RequestPeopleMsg {
            unit_ids: unit_ids.clone(),
        });
        asked.people = Some((unit_ids.clone(), now));
        if unit_ids.is_empty() {
            asked.domain = now;
        }
    }
    if who.is_none() {
        asked.people = None;
    }

    let cell = match view.get() {
        GameView::Cell => inside.cell(),
        GameView::Map if !nav.closed => selected.ids.last().map(GridCell::from_hex),
        _ => None,
    };
    let order = looked_at(*view.get(), &nav, &facts, &grid, cell, &chosen);
    if let Some(order) = &order
        && !asked
            .forecast
            .as_ref()
            .is_some_and(|(before, at)| before == order && fresh(*at))
        && let Some(mut sender) = forecasts.iter_mut().next()
    {
        sender.send::<ReliableGameChannel>(order.clone());
        asked.forecast = Some((order.clone(), now));
    }
    if order.is_none() {
        asked.forecast = None;
    }
}

/// The wheel of someone, around a skill.
pub fn pieces(game: &GameDataCache, state: &State, around: i16) -> Vec<Piece> {
    let links = game.people.links(around);
    PIECES
        .iter()
        .map(|slug| {
            let Some(skill) = game.people.by_slug(slug) else {
                return Piece::default();
            };
            let known = state.skill(skill.id);
            Piece {
                name: game
                    .name("skill", skill.id.into(), FRENCH)
                    .unwrap_or_default(),
                level: known.level,
                cap: known.cap,
                link: links
                    .iter()
                    .find(|(id, _)| *id == skill.id)
                    .map(|(_, link)| *link),
                chosen: skill.id == around,
            }
        })
        .collect()
}

/// A number that says why when pointed at. Low ones are on a yellow tag.
pub fn figure<'a>(
    p: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    told: &Told,
    bad: bool,
) -> EntityCommands<'a> {
    let mut number = value(p, theme, told.value.to_string(), bad);
    number.insert((Interaction::default(), Tooltip(told.why.clone())));
    number
}

/// Yellow when it asks for something.
pub fn value<'a>(
    p: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    words: impl Into<String>,
    bad: bool,
) -> EntityCommands<'a> {
    let (ink, ground) = if bad {
        (theme::ON_ACCENT, theme::WARN)
    } else {
        (theme::TEXT, Color::NONE)
    };
    p.spawn((
        Node {
            padding: UiRect::axes(px(7), px(1)),
            margin: px(-7).left(),
            ..default()
        },
        BackgroundColor(ground),
        children![(theme.bold(words, 15.0, ink), TextLayout::new_with_no_wrap())],
    ))
}
