//! A fight of the player's people, over the map: who stands, what happens, and what they can choose.
//! The server says everything; the seconds shown only go down.

use std::collections::BTreeMap;

use bevy::prelude::*;
use lightyear::prelude::MessageReceiver;
use shared::combat::{Action, COMBAT, Event, Posture, Reaction, What};
use shared::BiomeTypeEnum;
use shared::protocol::combat::{Choice, FightChoiceMsg, FightMsg, SetStanceMsg, Stage, Stance};

use super::facts::Facts;
use super::frame::*;
use super::orders::Order;
use super::{Drawn, Go, Kit, Region, show};
use crate::ui::systems::get_terrain_background_path;
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const CARD: f32 = 262.0;
const CENTRE: f32 = 440.0;
/// The last lines of the log on screen.
const LINES: usize = 5;

/// The fights under way, as the server last told.
#[derive(Resource, Default)]
pub struct Fights {
    /// With when it was told.
    pub all: BTreeMap<u64, (FightMsg, f32)>,
    /// The one that the next order is for; whoever they like until then.
    pub target: Option<usize>,
}

/// Chooses the one that the next order is for.
#[derive(Component)]
pub struct Target(pub usize);

/// The seconds left, until this time.
#[derive(Component)]
pub(super) struct Countdown(pub(super) f32);

#[derive(PartialEq)]
pub struct FightPanel {
    pub fight: FightMsg,
    /// Those of their people, in the order of the fighters.
    pub faces: Vec<Option<Handle<Image>>>,
    pub target: Option<usize>,
    /// When the time to choose runs out.
    pub until: f32,
    /// The land behind a duel, once it has begun.
    pub picture: Option<Handle<Image>>,
}

pub(super) fn receive(
    mut receivers: Query<&mut MessageReceiver<FightMsg>>,
    time: Res<Time>,
    mut fights: ResMut<Fights>,
) {
    for mut receiver in &mut receivers {
        for fight in receiver.receive() {
            fights.all.insert(fight.id, (fight, time.elapsed_secs()));
        }
    }
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<FightPanel>)>,
    clicked: Query<(&Interaction, &Target), Changed<Interaction>>,
    facts: Facts,
    mut fights: ResMut<Fights>,
) {
    for (interaction, target) in &clicked {
        if *interaction == Interaction::Pressed {
            fights.target = Some(target.0).filter(|_| fights.target != Some(target.0));
        }
    }
    // The one that waits for an answer first, and the oldest among them.
    let waits = |fight: &FightMsg| match fight.stage {
        // Nobody else waits for the player.
        _ if fight.duel.is_some() && !matches!(fight.stage, Stage::Over { .. }) => 0,
        Stage::React { .. } => 0,
        Stage::Choose { .. } | Stage::Offer { .. } => 1,
        Stage::Continuous | Stage::Challenge { .. } | Stage::Watch { .. } => 2,
        Stage::Over { .. } => 3,
    };
    let first = fights.all.values().min_by_key(|(fight, _)| (waits(fight), fight.id));
    let panel = first.map(|(fight, at)| {
        let seconds = match fight.stage {
            Stage::Offer { seconds, .. }
            | Stage::Choose { seconds, .. }
            | Stage::React { seconds, .. }
            | Stage::Challenge { seconds, .. }
            | Stage::Watch { seconds, .. } => seconds,
            _ => 0.0,
        };
        let begun = fight.turn > 0 || matches!(fight.stage, Stage::Choose { .. });
        let standing = |target: &usize| fight.fighters.get(*target).is_some_and(|one| one.stands);
        FightPanel {
            faces: match &fight.duel {
                Some(duel) => duel.lords.iter().map(|lord| Some(facts.face_of(&lord.face))).collect(),
                None => fight.fighters.iter().map(|one| Some(facts.person(one.unit_id?)?.face)).collect(),
            },
            picture: fight.duel.as_ref().filter(|_| begun).map(|_| {
                let biome = facts.world.get_cell(&fight.cell).map_or(BiomeTypeEnum::Grassland, |data| data.biome);
                kit.theme.image(&get_terrain_background_path(biome))
            }),
            target: fights.target.filter(standing),
            until: at + seconds,
            fight: fight.clone(),
        }
    });
    show(&mut commands, &mut kit, &drawn, panel);
}

pub(super) fn count_down(time: Res<Time>, mut words: Query<(&Countdown, &mut Text)>) {
    for (until, mut text) in &mut words {
        let left = Key::InSeconds.with((until.0 - time.elapsed_secs()).max(0.0).ceil());
        if text.0 != left {
            text.0 = left;
        }
    }
}

impl FightPanel {
    /// As in a sentence: « Bo », « le loup », « le 2e loup ».
    pub(super) fn name(&self, place: usize) -> String {
        let Some(one) = self.fight.fighters.get(place) else { return Key::Unknown.into() };
        let Some(slug) = &one.foe else { return one.name.clone() };
        let name = COMBAT.foe(slug).map_or_else(String::new, |foe| foe.name_fr.to_lowercase());
        let same = |i: usize| self.fight.fighters[i].foe == one.foe;
        let rank = (0..place).filter(|i| same(*i)).count() + 1;
        if (0..self.fight.fighters.len()).filter(|i| same(*i)).count() == 1 {
            return Key::TheBeast.with(name);
        }
        match rank {
            1 => Key::TheFirst.with(name),
            _ => Key::TheNth.with(rank).replacen("{}", &name, 1),
        }
    }

    fn sentence(&self, rank: usize, event: &Event) -> Option<String> {
        let name = |place: Option<usize>| place.map_or_else(String::new, |place| self.name(place));
        let (lost, returned) = match &event.what {
            What::Strike(strike) => (strike.lost, strike.returned),
            _ => (0, 0),
        };
        let words = event.what.sentence(rank)?;
        let words = words
            .replace("{a}", &name(event.by))
            .replace("{d}", &name(event.on))
            .replace("{n}", &lost.to_string())
            .replace("{r}", &returned.to_string());
        Some(capital(&words))
    }

    /// The last lines of the log.
    pub(super) fn sentences(&self, most: usize) -> Vec<String> {
        let said = self.fight.log.iter().enumerate();
        let mut said: Vec<String> = said.filter_map(|(i, event)| self.sentence(self.fight.rank + i, event)).collect();
        said.drain(..said.len().saturating_sub(most));
        said
    }

    fn title(&self) -> (String, String) {
        let turn = || Key::Turn.with(self.fight.turn.max(1));
        match &self.fight.stage {
            Stage::Offer { fights, .. } => {
                let effect = if *fights { Key::TheyWillFight } else { Key::TheyWillStepBack };
                (Key::AnEncounter.into(), effect.into())
            }
            // The last two are those of a duel.
            Stage::Continuous | Stage::Challenge { .. } | Stage::Watch { .. } => (turn(), Key::TheyFightAlone.into()),
            Stage::Choose { .. } => (Key::Turn.with(self.fight.turn + 1), Key::EveryoneChooses.into()),
            Stage::React { by, on, action, usual, .. } => {
                let blow = format!("{} : {}", capital(&self.name(*by)), action.rule().name_fr.to_lowercase());
                let usual = usual.map_or_else(String::new, |one| one.rule().name_fr.to_lowercase());
                (blow, Key::OtherwiseThey.with(self.name(*on)).replacen("{}", &usual, 1))
            }
            Stage::Over { won, .. } => {
                let end = if *won { Key::FightWon } else { Key::FightOver };
                (end.into(), String::new())
            }
        }
    }

    fn card(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, place: usize) {
        let one = &self.fight.fighters[place];
        let chosen = self.target == Some(place);
        let ink = if one.stands { theme::TEXT } else { theme::MUTED };
        let frame = Node { width: px(CARD), flex_shrink: 0.0, border: px(1).all(), ..default() };
        let mut card = p.spawn((frame, BorderColor::all(if chosen { theme::ACCENT } else { Color::NONE })));
        if one.foe.is_some() && one.stands {
            card.insert((Button, Target(place), Tooltip(Key::AimAt.into())));
        }
        card.with_children(|p| {
            panel(p, &kit.fabrics, Node { width: percent(100), ..default() }).with_children(|p| {
                p.spawn(row(11.0)).with_children(|p| {
                    if let Some(Some(face)) = self.faces.get(place) {
                        let face = Token { image: Some(face.clone()), ..default() };
                        token(p, &mut kit.tokens, face, vec2(47.0, 54.0));
                    }
                    p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(5.0) }).with_children(|p| {
                        p.spawn(row(8.0)).with_children(|p| {
                            p.spawn(theme.bold(capital(&self.name(place)), 17.0, ink));
                            if !one.stands {
                                let end = if one.life <= 0 { Key::OnTheGround } else { Key::Gone };
                                p.spawn(theme.text(end, theme::MUTED));
                            }
                        });
                        let part = one.life as f32 / one.max_life.max(1) as f32;
                        let color = if part < 0.35 { theme::BAD } else { theme::GOOD };
                        p.spawn(row(8.0)).with_children(|p| {
                            p.spawn(theme.icon("sante", 15.0, theme::TEXT));
                            p.spawn(Node { flex_grow: 1.0, ..default() }).with_children(|p| {
                                gauge(p, part, color).entry::<Node>().and_modify(|mut node| node.flex_grow = 1.0);
                            });
                            p.spawn(theme.bold(one.life.to_string(), 14.0, theme::TEXT));
                        });
                        p.spawn((row(5.0), Interaction::default(), Tooltip(Key::Breath.into()))).with_children(|p| {
                            p.spawn(theme.icon("energie", 15.0, theme::TEXT));
                            for i in 0..5 {
                                let color = if i < one.breath { theme::BREATH } else { theme::LINE_STRONG };
                                let dot = Node {
                                    width: px(11),
                                    height: px(11),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                };
                                p.spawn((dot, BackgroundColor(color)));
                            }
                        });
                    });
                });
            });
        });
    }

    /// The turns or not, which can change on the way.
    fn pace(&self, p: &mut ChildSpawnerCommands, theme: &Theme, by_turns: bool) {
        let words = [Key::ByTurns.fr(), Key::WithoutWaiting.fr()];
        segmented(p, theme, &words, usize::from(!by_turns), |i| self.says(Choice::Turns(i == 0)));
    }

    pub(super) fn says(&self, choice: Choice) -> Order {
        Order::Fight(FightChoiceMsg { id: self.fight.id, choice })
    }

    fn choices(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        match &self.fight.stage {
            Stage::Offer { fights, .. } => {
                if self.fight.dangerous {
                    p.spawn(theme.bold(Key::ItIsDangerous, 15.0, theme::WARN));
                }
                let (turns, alone) = if self.fight.dangerous {
                    (ButtonLook::Main, ButtonLook::Quiet)
                } else {
                    (ButtonLook::Quiet, ButtonLook::Main)
                };
                p.spawn(row(6.0)).with_children(|p| {
                    let home = if *fights { Key::GoHome } else { Key::StepBack };
                    button(p, theme, ButtonLook::Quiet, Some("maison"), home.fr(), 1.0)
                        .insert(self.says(Choice::Leave));
                    button(p, theme, turns, Some("sablier"), Key::FightByTurns.fr(), 1.3)
                        .insert(self.says(Choice::Turns(true)));
                    button(p, theme, alone, Some("epees"), Key::LetThemFight.fr(), 1.3)
                        .insert(self.says(Choice::Turns(false)));
                });
            }
            Stage::Continuous => self.pace(p, theme, false),
            // Those of a duel.
            Stage::Challenge { .. } | Stage::Watch { .. } => {}
            Stage::Choose { who, .. } => {
                for (by, actions, chosen) in who {
                    p.spawn(row(6.0)).with_children(|p| {
                        let ink = if *chosen { theme::MUTED } else { theme::TEXT };
                        p.spawn((
                            Node { width: px(92), flex_shrink: 0.0, ..default() },
                            children![theme.bold(self.name(*by), 15.0, ink)],
                        ));
                        if *chosen {
                            p.spawn(theme.text(Key::TheyAreReady, theme::MUTED));
                            return;
                        }
                        p.spawn(wrapped()).with_children(|p| for action in actions {
                            let rule = action.rule();
                            let order = Choice::Order { by: *by, action: *action, target: self.target };
                            let breath = match rule.breath {
                                0 => Key::NoBreath.into(),
                                cost if cost > 0 => Key::CostsBreath.with(cost),
                                back => Key::GivesBreath.with(-back),
                            };
                            button(p, theme, ButtonLook::Quiet, Some(icon(*action)), &rule.name_fr, 0.0)
                                .insert((self.says(order), Tooltip(breath)));
                        });
                    });
                }
                self.pace(p, theme, true);
            }
            Stage::React { on, choices, usual, .. } => {
                p.spawn(Node { flex_grow: 0.0, flex_basis: auto(), ..wrapped() }).with_children(|p| {
                    for (reaction, odds) in choices {
                        let look = if *usual == Some(*reaction) { ButtonLook::Main } else { ButtonLook::Quiet };
                        let words = match reaction {
                            Reaction::Brace => format!("{}, {}", reaction.rule().name_fr, Key::Always.fr()),
                            _ => format!("{}, {:.0}\u{a0}%", reaction.rule().name_fr, odds * 100.0),
                        };
                        let order = Choice::React { on: *on, reaction: *reaction };
                        button(p, theme, look, Some(reaction_icon(*reaction)), &words, 0.0)
                            .insert((self.says(order), Tooltip(effect(*reaction).into())));
                    }
                });
                self.pace(p, theme, true);
            }
            Stage::Over { .. } => {
                p.spawn(row(6.0)).with_children(|p| {
                    button(p, theme, ButtonLook::Quiet, Some("place"), Key::SeeThePlace.fr(), 1.0)
                        .insert(Go::Cell(self.fight.cell));
                    button(p, theme, ButtonLook::Main, None, Key::Close.fr(), 1.0)
                        .insert(Order::CloseFight(self.fight.id));
                });
            }
        }
    }
}

impl Region for FightPanel {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        if let Some(duel) = &self.fight.duel {
            return super::duel::draw(self, duel, p, kit);
        }
        let theme = kit.theme.clone();
        let over = matches!(self.fight.stage, Stage::Over { .. });
        let centre = Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            // Under the buttons of the map.
            top: px(122),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Start,
            column_gap: px(10),
            ..default()
        };
        p.spawn((centre, GlobalZIndex(19), Pickable::IGNORE)).with_children(|p| {
            let side = |p: &mut ChildSpawnerCommands, kit: &mut Kit, beasts: bool| {
                p.spawn((Node { width: px(CARD), ..column(6.0) }, Pickable::IGNORE)).with_children(|p| {
                    for (place, one) in self.fight.fighters.iter().enumerate() {
                        if one.foe.is_some() == beasts {
                            self.card(p, kit, &theme, place);
                        }
                    }
                });
            };
            side(p, kit, false);
            let node = Node { width: px(CENTRE + 130.0), ..default() };
            panel(p, &kit.fabrics, node).with_children(|p| {
                let (title, under) = self.title();
                p.spawn(row(8.0)).with_children(|p| {
                    p.spawn(theme.title(title, theme::TITLE));
                    spacer(p);
                    if !over && !matches!(self.fight.stage, Stage::Continuous) {
                        p.spawn(theme.icon("sablier", 17.0, theme::WARN));
                        p.spawn((theme.bold("", 17.0, theme::WARN), Countdown(self.until)));
                    }
                });
                if !under.is_empty() {
                    p.spawn(theme.text(under, theme::MUTED));
                }
                let lines: Vec<String> = match &self.fight.stage {
                    Stage::Over { report, .. } => report.clone(),
                    _ => self.sentences(LINES),
                };
                if !lines.is_empty() {
                    well(p, Node { padding: px(11).all(), ..column(4.0) }).with_children(|p| {
                        for line in lines {
                            p.spawn(theme.text(line, theme::TEXT));
                        }
                    });
                }
                self.choices(p, &theme);
            });
            side(p, kit, true);
        });
    }
}

/// Buttons as wide as their words, on as many lines as it takes.
fn wrapped() -> Node {
    Node { flex_grow: 1.0, flex_basis: px(0), flex_wrap: FlexWrap::Wrap, row_gap: px(6), ..row(6.0) }
}

pub(super) fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

pub(super) fn icon(action: Action) -> &'static str {
    match action {
        Action::Strike => "epees",
        Action::Heavy => "marteau",
        Action::Feint => "boucle",
        Action::Shoot => "point",
        Action::Guard => "bouclier",
        Action::LastStand => "flamme",
        Action::Flee => "fuite",
        Action::Yield => "drapeau",
    }
}

pub fn reaction_icon(reaction: Reaction) -> &'static str {
    match reaction {
        Reaction::Dodge => "esquive",
        Reaction::Parry => "parade",
        Reaction::Brace => "bouclier",
        Reaction::Counter => "epees",
    }
}

pub(super) fn effect(reaction: Reaction) -> Key {
    match reaction {
        Reaction::Dodge => Key::DodgeEffect,
        Reaction::Parry => Key::ParryEffect,
        Reaction::Brace => Key::BraceEffect,
        Reaction::Counter => Key::CounterEffect,
    }
}

/// What someone does in a fight when nobody chooses for them.
pub fn stance(p: &mut ChildSpawnerCommands, theme: &Theme, unit_id: u64, now: Stance) {
    let set = |stance| Order::Stance(SetStanceMsg { unit_id, stance });
    heading(p, theme, "epees", Key::InAFight);
    for postures in Posture::ALL.chunks(2) {
        p.spawn(Node { flex_shrink: 0.0, ..row(4.0) }).with_children(|p| {
            for posture in postures {
                let (rule, look) = (posture.rule(), look(*posture == now.posture));
                button(p, theme, look, None, &rule.name_fr, 1.0)
                    .insert((set(Stance { posture: *posture, ..now }), Tooltip(rule.rule_fr.clone())));
            }
        });
    }
    p.spawn(theme.text(Key::UsualReaction, theme::MUTED));
    p.spawn(Node { flex_shrink: 0.0, ..row(4.0) }).with_children(|p| {
        button(p, theme, look(now.reaction.is_none()), None, Key::TheBest.fr(), 1.0)
            .insert((set(Stance { reaction: None, ..now }), Tooltip(Key::TheBestEffect.into())));
        for reaction in Reaction::ALL {
            let words = format!("{}\n{}", reaction.rule().name_fr, effect(reaction).fr());
            button(p, theme, look(now.reaction == Some(reaction)), Some(reaction_icon(reaction)), "", 0.0)
                .insert((set(Stance { reaction: Some(reaction), ..now }), Tooltip(words)));
        }
    });
}

fn look(chosen: bool) -> ButtonLook {
    if chosen { ButtonLook::Active } else { ButtonLook::Quiet }
}
