//! The people: one in detail, all in a list, what they need, their families, their training.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;
use shared::goods;
use shared::people::{Need, Stat, StressLevel, settings};
use shared::protocol::InventoryItemData;
use shared::protocol::messages::EquipItemMsg;
use shared::protocol::people::{NeedState, WorkOrder};
use shared::{EquipmentSlotEnum, ProfessionEnum, trainable_professions};

use super::facts::{Facts, Person, now};
use super::families::{Tree, tree};
use super::frame::*;
use super::orders::Order;
use super::outlook::{State as How, Told, figure, pieces, value};
use super::pages::{STATS, Subject, Topic};
use super::person::{link, task};
use super::sheet::time_left;
use super::todo::{face, state};
use super::{Drawn, Go, Group, Kit, Nav, Region, clock, show};
use crate::states::{GameView, Overlay};
use crate::ui::resources::UnitSelectionState;
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const TABS: [(&str, Key); 5] = [
    ("pers", Key::Detail),
    ("liste", Key::List),
    ("assiette", Key::Needs),
    ("arbreg", Key::Families),
    ("ecole", Key::Training),
];

/// Where people wear something, as it is listed.
const SLOTS: [EquipmentSlotEnum; 9] = {
    use EquipmentSlotEnum::*;
    [MainHand, OffHand, Head, Chest, Hands, Legs, Feet, Back, Neck]
};

/// The tab where a trade is chosen.
pub const TRAINING: usize = 4;

/// Titles and widths of the list. Health and tools wait for the server.
const COLUMNS: [(Key, f32); 9] = [
    (Key::Name, 228.0),
    (Key::Trade_, 133.0),
    (Key::Work, 216.0),
    (Key::Place, 200.0),
    (Key::BestAt, 145.0),
    (Key::Health, 73.0),
    (Key::Energy, 72.0),
    (Key::StressLevel, 60.0),
    (Key::Tools, 60.0),
];

#[derive(PartialEq)]
pub struct People {
    pub tab: usize,
    pub detail: usize,
    /// Everyone, the free, the tired or the stressed.
    pub filter: usize,
    pub sort: usize,
    pub trade: usize,
    pub people: Vec<Person>,
    /// Index of the one shown.
    pub chosen: usize,
    /// What they wear, by place, then what they carry.
    pub worn: Vec<(EquipmentSlotEnum, Option<Object>)>,
    /// Where the player is choosing an object, and what could go there.
    pub open_slot: Option<usize>,
    pub choices: Vec<Object>,
    pub carried: Vec<(String, i32)>,
    pub weight: f32,
    /// Around a skill of the one shown.
    pub wheel: Option<Wheel>,
    /// Names of the skills that people know best.
    pub best_names: HashMap<i16, String>,
    pub needs: Option<Vec<NeedLine>>,
    pub trades: Vec<TradeLine>,
    pub lesson: Option<LessonView>,
    pub tree: Option<Tree>,
}

/// The wheel and the skill chosen on it.
#[derive(PartialEq)]
pub struct Wheel {
    pub pieces: Vec<Piece>,
    pub skill: i16,
    pub name: String,
    pub family: Option<(i16, String)>,
    pub level: f32,
    pub cap: f32,
    pub stats: Vec<(Stat, i32)>,
    /// What it makes, and the level it takes.
    pub makes: Vec<(i32, String, i32)>,
    pub strongest: Vec<(u64, String, Handle<Image>, i32)>,
    /// The simple gestures.
    pub gestures: Vec<(&'static str, String, i32)>,
}

/// What the domain uses for a need.
#[derive(PartialEq, Clone)]
pub struct NeedLine {
    pub need: Need,
    /// Expected everywhere, not only in the bigger domains.
    pub basic: bool,
    pub items: Vec<(String, String)>,
    pub all: String,
    /// How long, and whether it is short.
    pub lasts: Option<(String, bool)>,
    pub satisfaction: Option<f32>,
    pub happiness: i32,
}

#[derive(PartialEq, Clone)]
pub struct TradeLine {
    pub trade: ProfessionEnum,
    pub open: bool,
    /// The level they could reach, and the statistic that counts most.
    pub cap: Option<i32>,
    pub stat: Option<(Stat, i32)>,
    pub master: bool,
}

/// An object of the domain that someone wears, or could.
#[derive(PartialEq, Clone, Default)]
pub struct Object {
    pub id: u64,
    pub name: String,
    pub quality: f32,
    pub condition: f32,
    /// How far it can be repaired, once it was.
    pub best: Option<i32>,
    pub maker: String,
    /// Its materials, and their quality.
    pub made_of: String,
    /// The one who has it.
    pub with: Option<String>,
}

/// What learning the chosen trade takes.
#[derive(PartialEq, Clone)]
pub struct LessonView {
    /// Name, presence, time.
    pub master: Option<(String, i32, String)>,
    pub alone: String,
    /// When they are a companion, then a master.
    pub steps: [String; 2],
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<People>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    chosen: Res<UnitSelectionState>,
) {
    let open = *view.get() == GameView::People && *overlay.get() != Overlay::Events;
    let screen = open.then(|| {
        let mut people = facts.people();
        let sort = nav.at(Group::Sort);
        people.sort_by_cached_key(|person| match sort {
            1 => person.job_name().to_owned(),
            2 => person
                .task
                .as_ref()
                .map_or(String::new(), |task| task.name.clone()),
            3 => person.place.clone(),
            _ => {
                if person.lord {
                    String::new()
                } else {
                    person.name.clone()
                }
            }
        });
        // The best first, or those to look after.
        if sort >= 4 {
            people.sort_by_cached_key(|person| {
                let state = person.state.as_deref();
                state.map_or(i32::MAX, |state| match sort {
                    4 => -(state.best.level * 10.0) as i32,
                    6 => state.energy,
                    7 => -state.stress.value,
                    _ => 0,
                })
            });
        }
        let shown = people
            .iter()
            .position(|p| Some(p.id) == chosen.primary())
            .unwrap_or(0);
        let items = people
            .get(shown)
            .and_then(|person| facts.stock.get_inventory(person.id))
            .map_or(&[][..], |items| items);
        let person = people.get(shown);
        // The lord lends what people wear.
        let lord = facts.player.lord.as_ref().map(|lord| lord.id);
        let lent = lord.and_then(|lord| facts.stock.get_inventory(lord)).into_iter().flatten();
        let on_them = |item: &&InventoryItemData| {
            person.is_some_and(|one| item.worn.is_some_and(|(id, _)| id == one.id))
        };
        let worn = SLOTS.map(|slot| {
            let there = |item: &&InventoryItemData| item.worn.is_some_and(|(_, at)| at == slot);
            let item = lent.clone().filter(on_them).find(there);
            (slot, item.map(|item| object(&facts, &people, person, item)))
        });
        let open_slot = nav.at(Group::Slot).checked_sub(1).filter(|&i| i < SLOTS.len());
        let fits = |item: &&InventoryItemData| {
            let slot = facts.game.items.iter().find(|kind| kind.id == item.item_id);
            let slot = slot.and_then(|kind| kind.equipment_slot_id);
            open_slot.is_some_and(|i| slot == Some(SLOTS[i].to_id()))
        };
        let choices = lent.clone().filter(fits).filter(|item| !on_them(item));
        let choices = choices.map(|item| object(&facts, &people, person, item)).collect();
        let on_others = |item: &&InventoryItemData| item.worn.is_some() && !on_them(item);
        let loads = lent
            .clone()
            .filter(|item| on_them(item) && item.worn.map(|(id, _)| id) != lord)
            .chain(items.iter().filter(|item| !on_others(item)));
        let weight = loads.map(|i| i.weight_kg * i.quantity as f32).sum();
        let (trades, open) = person.map_or((vec![], 0), |person| trades(person.job));
        let trades = trades.into_iter().enumerate();
        People {
            wheel: person
                .and_then(|person| wheel_of(&facts, &people, person, nav.at(Group::Skill))),
            best_names: people
                .iter()
                .filter_map(|person| Some(person.state.as_ref()?.best.skill))
                .map(|skill| (skill, facts.skill(skill)))
                .collect(),
            needs: needs_of(&facts),
            trades: trades
                .map(|(i, trade)| trade_line(&facts, &people, person, trade, i < open))
                .collect(),
            lesson: person.and_then(|person| lesson_of(&facts, person, nav.at(Group::Trade))),
            tree: nav
                .kin
                .or(person.map(|person| person.id))
                .and_then(|id| tree(&facts, id)),
            tab: nav.at(Group::People),
            detail: nav.at(Group::Detail),
            filter: nav.at(Group::Filter),
            sort,
            trade: nav.at(Group::Trade),
            chosen: shown,
            worn: worn.to_vec(),
            open_slot,
            choices,
            carried: items
                .iter()
                .filter(|item| item.worn.is_none())
                .fold(BTreeMap::new(), |mut all, pile| {
                    *all.entry(facts.item(pile.item_id)).or_default() += pile.quantity;
                    all
                })
                .into_iter()
                .collect(),
            weight,
            people,
        }
    });
    show(&mut commands, &mut kit, &drawn, screen);
}

/// As shown to `wearer`: they know that they have it.
fn object(
    facts: &Facts,
    people: &[Person],
    wearer: Option<&Person>,
    item: &InventoryItemData,
) -> Object {
    let made_of = item.made_of.iter().map(|&(id, quality)| {
        format!("{} {quality:.0}", facts.item(id))
    });
    let holder = item.worn.and_then(|(id, _)| people.iter().find(|one| one.id == id));
    let holder = holder.filter(|one| !wearer.is_some_and(|wearer| wearer.id == one.id));
    Object {
        id: item.instance_id,
        name: facts.item(item.item_id),
        quality: goods::stars(item.quality),
        condition: goods::stars(item.condition),
        best: (item.condition_max < 100.0).then_some(item.condition_max as i32),
        maker: item
            .masterwork
            .then(|| Key::Masterwork.into())
            .into_iter()
            .chain(item.maker.as_ref().map(|name| Key::MadeBy.with(name)))
            .collect::<Vec<String>>()
            .join(" "),
        made_of: made_of.collect::<Vec<_>>().join(" · "),
        with: holder.map(|one| one.first_name.clone()),
    }
}

impl Object {
    fn draw<'a>(
        &self,
        p: &'a mut ChildSpawnerCommands,
        theme: &Theme,
        open: bool,
    ) -> EntityCommands<'a> {
        let mut drawn = line(p, open, 62.0);
        // As high as its history asks.
        drawn.entry::<Node>().and_modify(|mut node| {
            node.min_height = node.height;
            node.height = auto();
        });
        drawn.with_children(|p| {
            p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(0.0) }).with_children(|p| {
                p.spawn(theme.bold(self.name.clone(), 15.0, theme::TEXT));
                for words in [&self.maker, &self.made_of].into_iter().filter(|words| !words.is_empty()) {
                    p.spawn(theme.text(words.clone(), theme::MUTED));
                }
                if let Some(best) = self.best {
                    p.spawn(theme.text(Key::RepairedUpTo.with(best), theme::MUTED));
                }
                if let Some(name) = &self.with {
                    p.spawn(theme.text(Key::WithSomeone.with(name), theme::TEXT));
                }
            });
            p.spawn(column(2.0)).with_children(|p| {
                level(p, theme, Scale::Quality, self.quality);
                level(p, theme, Scale::State, self.condition);
            });
        });
        drawn
    }
}

/// What F1 is about.
pub fn subject(nav: &Nav, facts: &Facts, person: &Person) -> Option<Subject> {
    match (nav.at(Group::People), nav.at(Group::Detail)) {
        (0, 0) => {
            let rules = &facts.game.people;
            match nav.at(Group::Skill).checked_sub(1) {
                Some(piece) => Some(rules.by_slug(PIECES.get(piece)?)?.id),
                None => Some(person.state.as_ref()?.on_wheel(rules)),
            }
            .map(Subject::Skill)
        }
        (2, _) => Some(Subject::Topic(Topic::Happiness)),
        (3, _) => Some(Subject::Topic(Topic::Ageing)),
        (TRAINING, _) => {
            let trades = trades(person.job).0;
            let at = nav.at(Group::Trade).min(trades.len() - 1);
            Some(Subject::Job(trades[at]))
        }
        _ => Some(Subject::Job(person.job)),
    }
}

/// Every trade, and how many of the first ones can be learnt now. Their own comes first: they can
/// go on practising it.
pub fn trades(job: ProfessionEnum) -> (Vec<ProfessionEnum>, usize) {
    // A settler has no trade to go on with.
    let own =
        Some(job).filter(|job| !matches!(job, ProfessionEnum::Unknown | ProfessionEnum::Settler));
    let mut trades: Vec<_> = own.into_iter().collect();
    trades.extend(trainable_professions(&job));
    let open = trades.len();
    let others = (1..=18).filter_map(ProfessionEnum::from_id);
    trades.extend(
        others
            .filter(|trade| *trade != ProfessionEnum::Settler && !trades[..open].contains(trade))
            .collect::<Vec<_>>(),
    );
    (trades, open)
}

fn wheel_of(facts: &Facts, people: &[Person], person: &Person, chosen: usize) -> Option<Wheel> {
    let state = person.state.as_deref()?;
    let rules = &facts.game.people;
    let skill = match chosen.checked_sub(1) {
        Some(piece) => rules.by_slug(PIECES.get(piece)?)?,
        None => rules.skills.get(&state.on_wheel(rules))?,
    };
    let known = state.skill(skill.id);
    let crafts = facts
        .game
        .recipes
        .iter()
        .filter(|recipe| recipe.required_skill_id == Some(skill.id));
    let crafts = crafts.map(|recipe| {
        let name = facts.recipe(recipe.id);
        (recipe.result_item_id, name, recipe.required_skill_level)
    });
    let yields = facts
        .game
        .harvest_yields
        .iter()
        .filter(|y| y.skill_id == Some(skill.id));
    let yields = yields.map(|y| {
        let name = Key::Gather.with(facts.item(y.result_item_id));
        (y.result_item_id, name, 0)
    });
    let mut makes: Vec<(i32, String, i32)> = crafts.chain(yields).collect();
    makes.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.cmp(&b.1)));
    makes.dedup();
    let level = |person: &Person| {
        person
            .state
            .as_ref()
            .map_or(0.0, |s| s.skill(skill.id).level)
    };
    let mut strongest: Vec<&Person> = people
        .iter()
        .filter(|person| level(person) >= 1.0)
        .collect();
    strongest.sort_by(|a, b| level(b).total_cmp(&level(a)));
    let gestures = [
        ("digging", "pelle"),
        ("gathering", "pousse"),
        ("building", "maison"),
        ("transforming", "marteau"),
        ("defending", "bouclier"),
    ];
    Some(Wheel {
        pieces: pieces(&facts.game, state, skill.id),
        skill: skill.id,
        name: facts.skill(skill.id),
        family: skill.family.map(|id| (id, facts.family(id))),
        level: known.level,
        cap: known.cap,
        stats: skill
            .stats
            .iter()
            .map(|stat| (*stat, state.stats.get(*stat)))
            .collect(),
        makes,
        strongest: strongest
            .iter()
            .take(3)
            .map(|one| {
                (
                    one.id,
                    one.first_name.clone(),
                    one.face.clone(),
                    level(one) as i32,
                )
            })
            .collect(),
        gestures: gestures
            .into_iter()
            .filter_map(|(slug, icon)| {
                let id = rules.by_slug(slug)?.id;
                Some((icon, facts.skill(id), state.skill(id).level as i32))
            })
            .collect(),
    })
}

fn needs_of(facts: &Facts) -> Option<Vec<NeedLine>> {
    /// A stock is short under so many days.
    const SHORT: u64 = 3;
    facts.player.organization.as_ref()?;
    let domain = facts.outlook.domain.as_ref()?;
    let day = 86_400 / facts.game.speed_factor.max(1);
    let line = |state: &NeedState| {
        let count = text::decimal(state.daily);
        let rules = &facts.game.people.needs;
        NeedLine {
            need: state.need,
            basic: rules
                .iter()
                .any(|rule| rule.need == state.need && rule.expected_from <= 0),
            items: state
                .items
                .iter()
                .map(|(item, count)| (facts.item(*item), text::decimal(*count)))
                .collect(),
            all: match state.need {
                Need::Housing => {
                    let words = Key::PeopleAndBeds.with(domain.people);
                    words.replacen("{}", &domain.beds.to_string(), 1)
                }
                _ if state.daily == 0.0 => String::new(),
                Need::Food => Key::PartsOfFood.with(count),
                Need::Drink => Key::Drinks.with(count),
                Need::Clothing => Key::Garments.with(count),
                _ => Key::Logs.with(count),
            },
            lasts: state.lasts.map(|seconds| {
                let time = clock::duration(seconds.min(i32::MAX as u64) as i32);
                (
                    if seconds == 0 {
                        Key::UsedUp.into()
                    } else {
                        time
                    },
                    seconds < SHORT * day,
                )
            }),
            satisfaction: state
                .satisfaction
                .map(|had| (had * 10.0).round() as f32 / 2.0),
            happiness: state.happiness.round() as i32,
        }
    };
    let mut lines: Vec<NeedLine> = domain.needs.iter().map(line).collect();
    lines.sort_by_key(|line| !line.basic);
    Some(lines)
}

fn trade_line(
    facts: &Facts,
    people: &[Person],
    person: Option<&Person>,
    trade: ProfessionEnum,
    open: bool,
) -> TradeLine {
    let rules = &facts.game.people;
    let skill = rules
        .trade(trade.to_id())
        .main
        .and_then(|id| rules.skills.get(&id));
    let state = person.and_then(|person| person.state.as_deref());
    let level = |person: &Person| {
        let state = person.state.as_ref()?;
        Some(state.skill(skill?.id).level)
    };
    let own = person.and_then(level).unwrap_or(0.0);
    let ahead = |one: &&Person| {
        level(one).is_some_and(|level| level >= own + settings::MASTER_LEAD as f32)
            && person.is_some_and(|person| person.id != one.id && person.cell == one.cell)
    };
    TradeLine {
        trade,
        open,
        cap: state
            .zip(skill)
            .map(|(state, skill)| state.skill(skill.id).cap as i32),
        stat: state.zip(skill).and_then(|(state, skill)| {
            let first = *skill.stats.first()?;
            Some((first, state.stats.get(first)))
        }),
        master: people.iter().find(ahead).is_some(),
    }
}

fn lesson_of(facts: &Facts, person: &Person, trade: usize) -> Option<LessonView> {
    let trades = trades(person.job).0;
    let trade = trades[trade.min(trades.len() - 1)];
    let forecast = facts.outlook.forecast.as_ref()?;
    let asked = &forecast.asked;
    if asked.order != WorkOrder::Train(trade) || asked.unit_ids != [person.id] {
        return None;
    }
    let lesson = forecast.lesson.as_ref()?;
    let time = |seconds: Option<u64>| {
        let words = |seconds: u64| clock::duration(seconds.min(i32::MAX as u64) as i32);
        seconds.map_or(Key::OutOfReach.into(), words)
    };
    let day = |seconds: Option<u64>| {
        seconds.map_or(Key::OutOfReach.into(), |seconds| {
            clock::date(now() + seconds)
        })
    };
    let steps = lesson.taught.unwrap_or(lesson.alone);
    let master = lesson.master.clone().zip(lesson.taught);
    Some(LessonView {
        master: master.map(|((name, presence), taught)| (name, presence, time(taught.companion))),
        alone: time(lesson.alone.companion),
        steps: [day(steps.companion), day(steps.master)],
    })
}

/// Whether someone is among those the list is asked to show.
fn kept(person: &Person, filter: usize) -> bool {
    let state = person.state.as_deref();
    match filter {
        1 => person.task.is_none(),
        2 => state.is_some_and(|state| state.tired),
        3 => state.is_some_and(|state| state.level >= StressLevel::Worn),
        _ => true,
    }
}

impl Region for People {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let tabs_of = |p: &mut ChildSpawnerCommands| {
            let items = TABS.map(|(icon, key)| (icon, key.fr()));
            tabs(p, &theme, &items, self.tab, |i| Go::Tab(Group::People, i));
        };
        wide(p, kit).with_children(|p| match self.tab {
            0 => {
                columns(p).with_children(|p| {
                    // The tabs are wider, and go over the corner that the wheel leaves empty.
                    p.spawn(Node {
                        width: px(212),
                        flex_shrink: 0.0,
                        ..column(8.0)
                    })
                    .with_children(|p| {
                        p.spawn(Node {
                            width: px(310),
                            ..default()
                        })
                        .with_children(tabs_of);
                        self.names(p, kit, &theme);
                    });
                    main(p)
                        .insert(Node {
                            flex_grow: 1.0,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..column(12.0)
                        })
                        .with_children(|p| {
                            let Some(wheel) = &self.wheel else {
                                note(p, &theme, Key::NotYetKnown);
                                return;
                            };
                            self.draw_wheel(p, kit, &theme, wheel);
                        });
                    block(p, 374.0).with_children(|p| self.detail(p, kit, &theme));
                });
            }
            1 => self.list(p, kit, &theme, tabs_of),
            2 => {
                columns(p).with_children(|p| {
                    main(p).with_children(|p| {
                        tabs_of(p);
                        match &self.needs {
                            Some(needs) => draw_needs(p, &theme, needs),
                            None => note(p, &theme, Key::NeedsOfADomain),
                        }
                    });
                    block(p, 360.0).with_children(|p| self.lacks(p, kit, &theme));
                });
            }
            3 => {
                columns(p).with_children(|p| {
                    p.spawn(Node {
                        width: px(212),
                        flex_shrink: 0.0,
                        ..column(8.0)
                    })
                    .with_children(|p| {
                        p.spawn(Node {
                            width: px(310),
                            ..default()
                        })
                        .with_children(tabs_of);
                        self.names(p, kit, &theme);
                    });
                    main(p)
                        .insert(Node {
                            flex_grow: 1.0,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..column(12.0)
                        })
                        .with_children(|p| match &self.tree {
                            Some(tree) => tree.draw(p, kit, &theme),
                            None => note(p, &theme, Key::NotYetKnown),
                        });
                    block(p, 350.0).with_children(|p| match &self.tree {
                        Some(tree) => tree.detail(p, kit, &theme),
                        None => self.who(p, kit, &theme),
                    });
                });
            }
            _ => {
                tabs_of(p);
                self.training(p, kit, &theme);
            }
        });
    }
}

impl People {
    /// The people on the left, to choose whose detail is shown.
    fn names(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        scroll_list(p, "names").with_children(|p| {
            for (i, person) in self.people.iter().enumerate() {
                line(p, i == self.chosen, 60.0)
                    .insert(Go::Person(person.id))
                    .with_children(|p| {
                        face(p, kit, person);
                        let known = person.state.as_ref().and_then(|state| {
                            let level = state.best.level as i32;
                            self.best_names
                                .get(&state.best.skill)
                                .map(|name| format!("{name} {level}"))
                        });
                        let under = known.unwrap_or_else(|| person.job_name().into());
                        two_lines(p, theme, person.first_name.clone(), under);
                    });
            }
        });
    }

    fn who(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(person) = self.people.get(self.chosen) else {
            note(p, theme, Key::Nobody);
            return;
        };
        p.spawn(row(12.0)).with_children(|p| {
            face(p, kit, person);
            p.spawn((
                column(-2.0),
                children![
                    theme.title(person.first_name.clone(), theme::TITLE),
                    theme.text(person.job_name(), theme::MUTED)
                ],
            ));
        });
    }

    /// Their six statistics, with a bar each: 18 is the most.
    fn gifts(&self, p: &mut ChildSpawnerCommands, theme: &Theme, asked: &[Stat]) {
        let state = self
            .people
            .get(self.chosen)
            .and_then(|person| person.state.as_deref());
        for stat in STATS {
            let (icon, name) = text::stat(stat);
            let value = state.map(|state| state.stats.get(stat));
            p.spawn(row(11.0)).with_children(|p| {
                p.spawn(theme.icon(icon, 19.0, theme::TEXT));
                p.spawn(Node {
                    flex_grow: 1.0,
                    ..column(3.0)
                })
                .with_children(|p| {
                    p.spawn(theme.text(name, theme::TEXT));
                    let color = if asked.contains(&stat) {
                        theme::ACCENT
                    } else {
                        theme::GOOD
                    };
                    gauge(p, value.unwrap_or(0) as f32 / 18.0, color);
                });
                let words = value.map_or(Key::Unknown.into(), |value| value.to_string());
                p.spawn(theme.bold(words, 18.0, theme::TEXT));
            });
        }
    }

    fn draw_wheel(
        &self,
        p: &mut ChildSpawnerCommands,
        kit: &mut Kit,
        theme: &Theme,
        shown: &Wheel,
    ) {
        const SIZE: f32 = 594.0;
        let mark = |i| Go::Tab(Group::Skill, i + 1);
        let mut drawn = wheel(p, &mut kit.wheels, theme, &shown.pieces, SIZE, Some(mark));
        let Some(person) = self.people.get(self.chosen) else {
            return;
        };
        drawn.with_children(|p| {
            let face = Token {
                shape: Shape::Circle,
                image: Some(person.face.clone()),
                ..default()
            };
            token(p, &mut kit.tokens, face, Vec2::splat(SIZE * 0.18));
        });
    }

    fn detail(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(person) = self.people.get(self.chosen) else {
            note(p, theme, Key::Nobody);
            return;
        };
        p.spawn(row(12.0)).with_children(|p| {
            p.spawn(theme.title(person.name.clone(), theme::TITLE));
            let job = theme.text(person.job_name(), theme::MUTED);
            link(p, job, Go::Read(Subject::Job(person.job)));
        });
        if person.lord {
            note(p, theme, Key::ItIsYou);
        }
        let words = [
            Key::Skills.fr(),
            Key::StateAndLife.fr(),
            Key::Equipment.fr(),
        ];
        segmented(p, theme, &words, self.detail, |i| Go::Tab(Group::Detail, i));
        match self.detail {
            0 => match &self.wheel {
                Some(wheel) => skill(p, kit, theme, wheel, person),
                None => note(p, theme, Key::NotYetKnown),
            },
            1 => {
                task(p, theme, person);
                match person.state.as_deref() {
                    Some(state) => life(p, theme, person, state),
                    None => note(p, theme, Key::NotYetKnown),
                }
            }
            _ => {
                scroll_list(p, "equipment").with_children(|p| {
                    for (i, (slot, item)) in self.worn.iter().enumerate() {
                        let open = self.open_slot == Some(i);
                        let go = Go::Tab(Group::Slot, if open { 0 } else { i + 1 });
                        let place = text::worn_at(*slot);
                        match item {
                            Some(item) => {
                                item.draw(p, theme, open).insert((go, Tooltip(place.into())));
                            }
                            None => {
                                line(p, open, 40.0).insert(go).with_children(|p| {
                                    p.spawn(theme.icon("plus", 14.0, theme::MUTED));
                                    p.spawn(theme.text(place, theme::MUTED));
                                });
                            }
                        }
                        if open {
                            self.choices(p, theme, person, *slot, item.is_some());
                        }
                    }
                    let weight = format!("{:.1} kg", self.weight);
                    fact(p, theme, Some("poids"), Key::Carries, weight);
                    for (name, quantity) in &self.carried {
                        fact(p, theme, None, name.clone(), text::number(*quantity));
                    }
                });
            }
        }
    }

    /// What could go there instead.
    fn choices(
        &self,
        p: &mut ChildSpawnerCommands,
        theme: &Theme,
        person: &Person,
        slot: EquipmentSlotEnum,
        filled: bool,
    ) {
        let give = |instance_id| {
            Order::Equip(EquipItemMsg { unit_id: person.id, slot, instance_id })
        };
        p.spawn(theme.text(Key::PutOn, theme::MUTED));
        if self.choices.is_empty() {
            note(p, theme, Key::NothingToWear);
        }
        for item in &self.choices {
            item.draw(p, theme, false).insert(give(Some(item.id)));
        }
        if filled {
            p.spawn(Node { flex_shrink: 0.0, ..row(0.0) }).with_children(|p| {
                button(p, theme, ButtonLook::Quiet, None, Key::TakeOff.fr(), 1.0)
                    .insert(give(None));
            });
        }
        rule(p);
    }

    fn list(
        &self,
        p: &mut ChildSpawnerCommands,
        kit: &mut Kit,
        theme: &Theme,
        tabs_of: impl Fn(&mut ChildSpawnerCommands),
    ) {
        p.spawn(row(6.0)).with_children(|p| {
            tabs_of(p);
            spacer(p);
            for (i, icon, tip) in [
                (0, "tous", Key::Everyone),
                (1, "ok", Key::FreeOnes),
                (2, "energie", Key::TiredOnes),
                (3, "stress", Key::StressedOnes),
            ] {
                let look = if i == self.filter {
                    ButtonLook::Active
                } else {
                    ButtonLook::Quiet
                };
                let count = self.people.iter().filter(|person| kept(person, i)).count();
                button(p, theme, look, Some(icon), &count.to_string(), 0.0)
                    .insert((Go::Tab(Group::Filter, i), Tooltip(tip.into())));
            }
        });
        p.spawn(column(0.0)).with_children(|p| {
            let titles = COLUMNS.map(|(key, width)| (key.fr(), width));
            table_header(p, theme, &titles, self.sort, |i| Go::Tab(Group::Sort, i));
        });
        scroll_list(p, "people").with_children(|p| {
            for person in self
                .people
                .iter()
                .filter(|person| kept(person, self.filter))
            {
                table_row(p).with_children(|p| {
                    let widths = COLUMNS.map(|column| column.1);
                    cell(p, widths[0]).with_children(|p| {
                        face(p, kit, person);
                        let name = theme.bold(person.name.clone(), 15.0, theme::TEXT);
                        link(p, name, Go::Detail(person.id));
                    });
                    cell(p, widths[1]).with_children(|p| {
                        let name = theme.text(person.job_name(), theme::TEXT);
                        link(p, name, Go::Read(Subject::Job(person.job)));
                    });
                    cell(p, widths[2]).with_children(|p| match &person.task {
                        Some(task) => {
                            p.spawn(column(-2.0)).with_children(|p| {
                                p.spawn(theme.text(task.name.clone(), theme::TEXT));
                                time_left(p, theme, &task.end);
                            });
                        }
                        None => state(p, theme, person),
                    });
                    cell(p, widths[3]).with_children(|p| {
                        let place = theme.text(person.place.clone(), theme::TEXT);
                        link(p, place, Go::Cell(person.cell));
                    });
                    let state = person.state.as_deref();
                    let unknown = |p: &mut ChildSpawnerCommands, width| {
                        cell(p, width).with_child(theme.text(Key::Unknown, theme::MUTED));
                    };
                    let Some(state) = state else {
                        widths[4..].iter().for_each(|width| unknown(p, *width));
                        return;
                    };
                    cell(p, widths[4]).with_children(|p| {
                        let name = self
                            .best_names
                            .get(&state.best.skill)
                            .map_or("", |name| name);
                        let best = format!("{name} {}", state.best.level as i32);
                        p.spawn(theme.bold(best, 15.0, theme::TEXT));
                    });
                    unknown(p, widths[5]);
                    cell(p, widths[6]).with_children(|p| {
                        value(p, theme, state.energy.to_string(), state.tired);
                    });
                    cell(p, widths[7]).with_children(|p| {
                        figure(p, theme, &state.stress, state.level >= StressLevel::Worn);
                    });
                    unknown(p, widths[8]);
                });
            }
        });
    }

    /// Every trade; those the person can learn now come first.
    fn training(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(person) = self.people.get(self.chosen) else {
            note(p, theme, Key::Nobody);
            return;
        };
        let trades = &self.trades;
        let shown = &trades[self.trade.min(trades.len() - 1)];
        let asked: Vec<Stat> = shown.stat.map(|(stat, _)| stat).into_iter().collect();
        columns(p).with_children(|p| {
            block(p, 262.0).with_children(|p| {
                self.who(p, kit, theme);
                self.gifts(p, theme, &asked);
            });
            main(p)
                .insert(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    flex_wrap: FlexWrap::Wrap,
                    align_content: AlignContent::Start,
                    column_gap: px(6),
                    row_gap: px(6),
                    ..default()
                })
                .with_children(|p| {
                    for (i, line) in trades.iter().enumerate() {
                        let ink = if line.open { theme::TEXT } else { theme::MUTED };
                        let edge = if line == shown {
                            theme::ACTIVE
                        } else {
                            Color::NONE
                        };
                        p.spawn((
                            Button,
                            Go::Tab(Group::Trade, i),
                            Hover(theme::WELL, theme::LINE),
                            BackgroundColor(theme::WELL),
                            BorderColor::all(edge),
                            Node {
                                width: px(130),
                                height: px(105),
                                border: px(2).all(),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                ..column(5.0)
                            },
                        ))
                        .with_children(|p| {
                            p.spawn(theme.icon(text::job_icon(line.trade), 28.0, ink));
                            p.spawn(theme.bold(line.trade.to_name_fr(), 15.0, ink));
                            if line.open {
                                stars(p, theme, line.cap);
                            }
                            if line.open && line.master {
                                let place = Node {
                                    position_type: PositionType::Absolute,
                                    top: px(5),
                                    right: px(5),
                                    ..default()
                                };
                                p.spawn((
                                    place,
                                    Interaction::default(),
                                    Tooltip(Key::AMasterIsThere.into()),
                                    children![theme.icon("pers", 14.0, theme::ACCENT)],
                                ));
                            }
                        });
                    }
                });
            block(p, 330.0).with_children(|p| {
                p.spawn(row(12.0)).with_children(|p| {
                    p.spawn(theme.icon(text::job_icon(shown.trade), 30.0, theme::TEXT));
                    p.spawn(column(-2.0)).with_children(|p| {
                        let name = theme.title(shown.trade.to_name_fr(), theme::TITLE);
                        link(p, name, Go::Read(Subject::Job(shown.trade)));
                        if let Some((stat, value)) = shown.stat {
                            let words = format!("{} {value}", text::stat(stat).1.fr());
                            p.spawn(theme.text(words, theme::MUTED));
                        }
                    });
                    spacer(p);
                    stars(p, theme, shown.cap);
                });
                if !shown.open {
                    let from = Key::CannotLearn.with(person.job.to_name_fr().to_lowercase());
                    p.spawn(theme.text(from, theme::MUTED));
                    return;
                }
                let Some(lesson) = &self.lesson else {
                    note(p, theme, Key::NotYetKnown);
                    return;
                };
                // The server takes the best master there, whenever there is one.
                if let Some((name, presence, time)) = &lesson.master {
                    let title = Key::WithMaster.with(name);
                    way(
                        p,
                        theme,
                        "pers",
                        title,
                        Key::MasterPresence.with(presence),
                        time,
                        true,
                    );
                }
                let alone = lesson.master.is_none();
                let (title, words) = (Key::ByPractice.into(), Key::FromGestures.into());
                way(p, theme, "marteau", title, words, &lesson.alone, alone);
                steps(p, theme, &lesson.steps);
                spacer(p);
                if let Some(state) = person.state.as_deref() {
                    if state.level >= StressLevel::Worn {
                        note(p, theme, Key::WornOut);
                    } else if state.tired {
                        note(p, theme, Key::RestsFirst);
                    }
                }
                if person.task.as_ref().is_some_and(|task| task.work.is_none()) {
                    note(p, theme, Key::Busy);
                } else {
                    let time = lesson
                        .master
                        .as_ref()
                        .map_or(&lesson.alone, |master| &master.2);
                    let word = if *time == Key::OutOfReach.fr() {
                        Key::Start.into()
                    } else {
                        Key::StartFor.with(time)
                    };
                    p.spawn(row(0.0)).with_children(|p| {
                        button(p, theme, ButtonLook::Main, None, &word, 1.0)
                            .insert(Order::Train(shown.trade));
                    });
                }
            });
        });
    }

    fn lacks(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        p.spawn(theme.title(Key::WhoLacksWhat, 23.0));
        rule(p);
        let lacks = |person: &Person| person.state.as_ref().map_or(0, |state| state.lacks.len());
        let mut lacking: Vec<&Person> = self
            .people
            .iter()
            .filter(|person| lacks(person) > 0)
            .collect();
        lacking.sort_by_key(|person| std::cmp::Reverse(lacks(person)));
        if lacking.is_empty() {
            note(p, theme, Key::NobodyLacks);
        }
        scroll_list(p, "lacks").with_children(|p| {
            for person in &lacking {
                let Some(state) = person.state.as_deref() else {
                    continue;
                };
                line(p, false, 58.0)
                    .insert(Go::Detail(person.id))
                    .with_children(|p| {
                        face(p, kit, person);
                        p.spawn(Node {
                            flex_grow: 1.0,
                            ..default()
                        })
                        .with_child(theme.bold(
                            person.first_name.clone(),
                            15.0,
                            theme::TEXT,
                        ));
                        for need in state.lacks.iter().take(4) {
                            p.spawn((
                                Node {
                                    width: px(30),
                                    height: px(30),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                                BackgroundColor(theme::WARN),
                                Interaction::default(),
                                Tooltip(text::need(*need).into()),
                                children![theme.icon(
                                    text::need_icon(*need),
                                    18.0,
                                    theme::ON_ACCENT
                                )],
                            ));
                        }
                        p.spawn(theme.icon("joie", 14.0, theme::MUTED));
                        figure(p, theme, &state.happiness, state.happiness.value < 50);
                    });
            }
        });
        if lacking.iter().any(|person| {
            person
                .state
                .as_ref()
                .is_some_and(|state| state.lacks.contains(&Need::Housing))
        }) {
            p.spawn(row(0.0)).with_children(|p| {
                button(p, theme, ButtonLook::Main, None, Key::BuildAHome.fr(), 1.0)
                    .insert(Go::Homes);
            });
        }
    }
}

/// The skill chosen on the wheel.
fn skill(
    p: &mut ChildSpawnerCommands,
    kit: &mut Kit,
    theme: &Theme,
    wheel: &Wheel,
    person: &Person,
) {
    p.spawn(row(10.0)).with_children(|p| {
        let name = theme.title(wheel.name.clone(), theme::TITLE);
        link(p, name, Go::Read(Subject::Skill(wheel.skill)));
        if let Some((id, name)) = &wheel.family {
            let name = theme.text(name.clone(), theme::MUTED);
            link(p, name, Go::Read(Subject::SkillFamily(*id)));
        }
        spacer(p);
        p.spawn(theme.title((wheel.level as i32).to_string(), theme::TITLE));
    });
    // The mark says how far they can go.
    let cap = Key::AtHisBest.with(wheel.cap as i32);
    gauge(p, wheel.level / 20.0, theme::ACCENT)
        .insert((Interaction::default(), Tooltip(cap.clone())))
        .with_child((
            Node {
                position_type: PositionType::Absolute,
                left: percent(wheel.cap * 5.0),
                top: px(-6),
                width: px(3),
                height: px(17),
                margin: px(-3).left(),
                ..default()
            },
            BackgroundColor(Color::WHITE),
        ));
    p.spawn(theme.text(cap, theme::MUTED));
    p.spawn(row(8.0)).with_children(|p| {
        for (stat, value) in &wheel.stats {
            let (icon, name) = text::stat(*stat);
            let node = Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                padding: UiRect::axes(px(10), px(6)),
                ..row(9.0)
            };
            well(p, node).with_children(|p| {
                p.spawn(theme.icon(icon, 18.0, theme::TEXT));
                p.spawn(column(-3.0)).with_children(|p| {
                    p.spawn(theme.bold(value.to_string(), 18.0, theme::TEXT));
                    let name = theme.text(name, theme::TEXT);
                    link(p, name, Go::Read(Subject::Stat(*stat)));
                });
            });
        }
    });
    scroll_list(p, "makes").with_children(|p| {
        if wheel.makes.is_empty() {
            return;
        }
        p.spawn(theme.text(Key::MakesPossible, theme::MUTED));
        let node = Node {
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(5),
            padding: px(5).vertical(),
            ..row(5.0)
        };
        p.spawn(node).with_children(|p| {
            for (item, name, needed) in &wheel.makes {
                let able = wheel.level >= *needed as f32;
                let ink = if able { theme::TEXT } else { theme::MUTED };
                let node = Node {
                    padding: UiRect::axes(px(8), px(3)),
                    ..row(6.0)
                };
                let mut chip = well(p, node);
                chip.with_children(|p| {
                    if !able {
                        p.spawn(theme.icon("verrou", 12.0, theme::MUTED));
                    }
                    let name = theme.text(name.clone(), ink);
                    link(p, name, Go::Read(Subject::Item(*item)));
                });
                if *needed > 0 {
                    chip.insert((
                        Interaction::default(),
                        Tooltip(Key::AsksForLevel.with(needed)),
                    ));
                }
            }
        });
    });
    p.spawn(row(6.0)).with_children(|p| {
        let experience = person.state.as_ref().map(|state| state.experience);
        let experience = experience.map(|level| ("pers", Key::Experience.into(), level));
        for (icon, name, level) in wheel.gestures.iter().cloned().chain(experience) {
            let node = Node {
                flex_grow: 1.0,
                height: px(38),
                justify_content: JustifyContent::Center,
                ..row(6.0)
            };
            well(p, node)
                .insert((Interaction::default(), Tooltip(name)))
                .with_children(|p| {
                    p.spawn(theme.icon(icon, 15.0, theme::TEXT));
                    p.spawn(theme.bold(level.to_string(), 15.0, theme::TEXT));
                });
        }
    });
    if wheel.strongest.is_empty() {
        return;
    }
    p.spawn(theme.text(Key::Strongest, theme::MUTED));
    p.spawn(row(6.0)).with_children(|p| {
        for (id, name, face, level) in &wheel.strongest {
            line(p, false, 50.0)
                .insert((
                    Go::Person(*id),
                    Node {
                        flex_grow: 1.0,
                        flex_basis: px(0),
                        height: px(50),
                        padding: px(4).horizontal(),
                        overflow: Overflow::clip(),
                        ..row(6.0)
                    },
                ))
                .with_children(|p| {
                    let face = Token {
                        image: Some(face.clone()),
                        ..default()
                    };
                    token(p, &mut kit.tokens, face, vec2(32.0, 37.0));
                    two_lines(p, theme, level.to_string(), name.clone());
                });
        }
    });
}

/// State and life: what they feel, what they need, who they are, what they went through.
fn life(p: &mut ChildSpawnerCommands, theme: &Theme, person: &Person, state: &How) {
    let bar = |p: &mut ChildSpawnerCommands, icon, name: Key, told: Told, words: Key, bad, full| {
        let color = if bad { theme::WARN } else { theme::GOOD };
        p.spawn((
            Node {
                min_height: px(44),
                flex_shrink: 0.0,
                ..row(12.0)
            },
            Interaction::default(),
            Tooltip(if told.why.is_empty() {
                name.into()
            } else {
                told.why
            }),
        ))
        .with_children(|p| {
            p.spawn(theme.icon(icon, 20.0, theme::TEXT));
            p.spawn(Node {
                flex_grow: 1.0,
                ..column(3.0)
            })
            .with_children(|p| {
                p.spawn(row(6.0)).with_children(|p| {
                    p.spawn(theme.text(name, theme::TEXT));
                    p.spawn(theme.text(words, theme::MUTED));
                    spacer(p);
                    p.spawn(theme.bold(told.value.to_string(), 15.0, theme::TEXT));
                });
                gauge(p, told.value as f32 / full, color);
            });
        });
    };
    let energy = match state.energy {
        _ if state.tired => Key::MustRest,
        ..60 => Key::SoonTired,
        _ => Key::Rested,
    };
    let stress = match state.level {
        StressLevel::Calm => Key::Calm,
        StressLevel::Tense => Key::Tense,
        StressLevel::Worn => Key::WornOut,
        StressLevel::Crisis => Key::InCrisis,
    };
    let mood = match state.happiness.value {
        ..25 => Key::Miserable,
        25..50 => Key::SoSo,
        _ => Key::Happy,
    };
    scroll_list(p, "life").with_children(|p| {
        let plain = Told {
            value: state.energy,
            why: String::new(),
        };
        bar(p, "energie", Key::Energy, plain, energy, state.tired, 100.0);
        let bad = state.level >= StressLevel::Tense;
        bar(
            p,
            "stress",
            Key::StressLevel,
            state.stress.clone(),
            stress,
            bad,
            100.0,
        );
        let bad = state.happiness.value < 50;
        bar(
            p,
            "joie",
            Key::Happiness,
            state.happiness.clone(),
            mood,
            bad,
            100.0,
        );
        p.spawn((
            Node {
                min_height: px(31),
                flex_shrink: 0.0,
                ..row(12.0)
            },
            Interaction::default(),
            Tooltip(state.speed.why.clone()),
        ))
        .with_children(|p| {
            p.spawn(theme.icon("sablier", 18.0, theme::TEXT));
            p.spawn(theme.text(Key::WorkSpeed, theme::TEXT));
            spacer(p);
            let speed = format!("{}\u{a0}%", state.speed.value);
            p.spawn(theme.bold(speed, 15.0, theme::TEXT));
        });
        // One face for a fifth.
        p.spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(6),
            padding: px(8).vertical(),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|p| {
            for (need, had) in &state.needs {
                p.spawn((
                    Node {
                        width: percent(50),
                        ..row(9.0)
                    },
                    Interaction::default(),
                    Tooltip(text::need(*need).into()),
                ))
                .with_children(|p| {
                    p.spawn(theme.icon(text::need_icon(*need), 18.0, theme::TEXT));
                    level(p, theme, Scale::Satisfaction, had * 5.0);
                });
            }
        });
        if !state.traits.is_empty() {
            p.spawn(Node {
                flex_shrink: 0.0,
                padding: px(6).vertical(),
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(4),
                ..row(6.0)
            })
            .with_children(|p| {
                p.spawn(theme.text(Key::Traits, theme::MUTED));
                for (name, one) in &state.traits {
                    let bad = one.is_affliction();
                    let (ink, ground) = if bad {
                        (theme::ON_ACCENT, theme::WARN)
                    } else {
                        (theme::TEXT, theme::LINE_STRONG)
                    };
                    p.spawn((
                        Node {
                            padding: UiRect::axes(px(8), px(1)),
                            ..default()
                        },
                        BackgroundColor(ground),
                    ))
                    .with_children(|p| {
                        let name = theme.bold(name.clone(), 15.0, ink);
                        link(p, name, Go::Read(Subject::Trait(*one)));
                    });
                }
            });
        }
        fact(p, theme, None, Key::Age, Key::YearsOld.with(state.age));
        fact(p, theme, Some("place"), Key::Place, person.place.clone());
        fact(
            p,
            theme,
            Some("pieces"),
            Key::Purse,
            text::number(person.coins),
        );
        if !state.story.is_empty() {
            p.spawn((
                Node {
                    padding: px(8).top(),
                    flex_shrink: 0.0,
                    ..default()
                },
                children![theme.text(Key::LifeStory, theme::MUTED)],
            ));
        }
        for (when, what) in &state.story {
            p.spawn(Node {
                min_height: px(28),
                flex_shrink: 0.0,
                ..row(10.0)
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        width: px(96),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    children![theme.text(when.clone(), theme::MUTED)],
                ));
                p.spawn(Node {
                    flex_shrink: 1.0,
                    ..default()
                })
                .with_child(theme.text(what.clone(), theme::TEXT));
            });
        }
    });
}

/// How far a trade can take them: a star for four levels.
fn stars(p: &mut ChildSpawnerCommands, theme: &Theme, cap: Option<i32>) {
    if let Some(cap) = cap {
        level(p, theme, Scale::Quality, cap as f32 / 4.0)
            .insert((Interaction::default(), Tooltip(Key::AtHisBest.with(cap))));
    }
}

/// A way of learning, and the time to become a companion.
fn way(
    p: &mut ChildSpawnerCommands,
    theme: &Theme,
    icon: &str,
    title: String,
    words: String,
    time: &str,
    lit: bool,
) {
    let node = Node {
        padding: UiRect::axes(px(12), px(9)),
        border: px(2).all(),
        ..row(13.0)
    };
    let edge = if lit { theme::ACTIVE } else { Color::NONE };
    well(p, node)
        .insert(BorderColor::all(edge))
        .with_children(|p| {
            p.spawn(theme.icon(icon, 22.0, theme::TEXT));
            p.spawn(Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                ..column(0.0)
            })
            .with_children(|p| {
                p.spawn(row(6.0)).with_children(|p| {
                    p.spawn(theme.bold(title, 15.0, theme::TEXT));
                    spacer(p);
                    p.spawn(theme.bold(time, 15.0, theme::TEXT));
                });
                p.spawn(theme.text(words, theme::MUTED));
            });
        });
}

/// Apprentice, companion, master: three points on a line, and when.
fn steps(p: &mut ChildSpawnerCommands, theme: &Theme, days: &[String; 2]) {
    p.spawn(Node {
        padding: px(10).top(),
        ..default()
    })
    .with_children(|p| {
        let today = Key::Today.fr().to_owned();
        let points = [Key::Apprentice, Key::Companion, Key::MasterOf];
        let when = [&today, &days[0], &days[1]];
        for (i, (name, when)) in points.into_iter().zip(when).enumerate() {
            p.spawn(Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                align_items: AlignItems::Center,
                ..column(1.0)
            })
            .with_children(|p| {
                // Each half of the line, but none before the first nor after the last.
                for (side, there) in [(0.0, i > 0), (50.0, i < 2)] {
                    if there {
                        p.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(side),
                                top: px(8),
                                width: percent(50),
                                height: px(2),
                                ..default()
                            },
                            BackgroundColor(theme::MUTED),
                        ));
                    }
                }
                p.spawn((
                    Node {
                        width: px(18),
                        height: px(18),
                        border: px(3).all(),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(theme::ACTIVE),
                    BackgroundColor(if i == 0 { theme::ACCENT } else { theme::SOLID }),
                ));
                p.spawn(theme.bold(name, 15.0, theme::TEXT));
                p.spawn(theme.text(when.clone(), theme::MUTED));
            });
        }
    });
}

/// What the domain needs each day, and how long it has it for.
fn draw_needs(p: &mut ChildSpawnerCommands, theme: &Theme, needs: &[NeedLine]) {
    const SHOWN: usize = 3;
    let columns = [
        (Key::ToLive, 145.0),
        (Key::EatenDaily, 262.0),
        (Key::InAll, 142.0),
        (Key::LastsFor, 72.0),
        (Key::Satisfaction, 113.0),
        (Key::Happiness, 70.0),
    ];
    p.spawn(Node {
        height: px(theme::TARGET),
        ..row(0.0)
    })
    .with_children(|p| {
        for (title, width) in columns {
            cell(p, width).with_child(theme.text(title, theme::MUTED));
        }
    });
    for (i, line) in needs.iter().enumerate() {
        if !line.basic && i > 0 && needs[i - 1].basic {
            p.spawn((
                Node {
                    height: px(32),
                    ..row(0.0)
                },
                children![theme.text(Key::ToLiveWell, theme::MUTED)],
            ));
        }
        table_row(p)
            .insert(Node {
                height: px(50),
                border: px(1).bottom(),
                flex_shrink: 0.0,
                ..row(0.0)
            })
            .with_children(|p| {
                cell(p, columns[0].1).with_children(|p| {
                    p.spawn(theme.icon(text::need_icon(line.need), 20.0, theme::TEXT));
                    let name = theme.bold(text::need(line.need), 15.0, theme::TEXT);
                    link(p, name, Go::Read(Subject::Need(line.need)));
                });
                let words = |(name, count): &(String, String)| format!("{name} {count}");
                let mut items = cell(p, columns[1].1);
                items.insert(Node {
                    width: px(columns[1].1),
                    overflow: Overflow::clip(),
                    ..row(5.0)
                });
                items.with_children(|p| {
                    for item in line.items.iter().take(SHOWN) {
                        let node = Node {
                            padding: UiRect::axes(px(7), px(2)),
                            ..default()
                        };
                        well(p, node).with_child((
                            theme.text(words(item), theme::TEXT),
                            TextLayout::new_with_no_wrap(),
                        ));
                    }
                    let more = line.items.len().saturating_sub(SHOWN);
                    if more > 0 {
                        p.spawn(theme.text(format!("+{more}"), theme::MUTED));
                    }
                });
                if line.items.len() > SHOWN {
                    let all: Vec<String> = line.items.iter().map(words).collect();
                    items.insert((Interaction::default(), Tooltip(all.join("\n"))));
                }
                cell(p, columns[2].1).with_child(theme.text(line.all.clone(), theme::TEXT));
                cell(p, columns[3].1).with_children(|p| {
                    if let Some((time, short)) = &line.lasts {
                        value(p, theme, time.clone(), *short);
                    }
                });
                cell(p, columns[4].1).with_children(|p| match line.satisfaction {
                    Some(had) => {
                        level(p, theme, Scale::Satisfaction, had);
                    }
                    None => {
                        p.spawn(theme.text(Key::Unknown, theme::MUTED));
                    }
                });
                cell(p, columns[5].1).with_children(|p| {
                    let ink = match line.happiness {
                        ..0 => theme::BAD,
                        0 => theme::TEXT,
                        _ => theme::GOOD,
                    };
                    p.spawn(theme.bold(text::signed(line.happiness), 15.0, ink));
                });
            });
    }
}
