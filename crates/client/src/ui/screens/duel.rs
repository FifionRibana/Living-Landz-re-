//! A duel, over the land where it happens: the two lords face to face, and what ours can do. It never
//! says anything of what the other one chooses.

use bevy::prelude::*;
use shared::combat::{Action, COMBAT, Reaction};
use shared::protocol::combat::{Choice, Duel, Stage};

use super::Kit;
use super::fight::{Countdown, FightPanel, capital, effect, icon, reaction_icon};
use super::frame::spacer;
use super::orders::Order;
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const FACE: Vec2 = vec2(190.0, 212.0);
const CARD: f32 = 302.0;
const CENTRE: f32 = 462.0;
const HEADER: f32 = 60.0;
const TOP: f32 = 70.0;
/// Under the buttons of the map, as long as the duel has not begun.
const LOWER: f32 = 122.0;
const SIDE: f32 = 59.0;
/// The last lines of the log on screen.
const LINES: usize = 7;

pub(super) fn draw(panel: &FightPanel, duel: &Duel, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme.clone();
    let whole = Node {
        position_type: PositionType::Absolute,
        left: px(0),
        right: px(0),
        top: px(0),
        bottom: px(0),
        ..default()
    };
    if let Some(picture) = &panel.picture {
        // It hides the map and its buttons, not the header.
        let land = Node { top: px(HEADER), ..whole.clone() };
        p.spawn((land, ImageNode::new(picture.clone()), GlobalZIndex(18), Interaction::default(), Pickable::default()));
    }
    p.spawn((whole, GlobalZIndex(19), Pickable::IGNORE)).with_children(|p| {
        lord(panel, duel, p, kit, &theme, duel.mine, Node { left: px(SIDE), ..default() });
        lord(panel, duel, p, kit, &theme, 1 - duel.mine, Node { right: px(SIDE), ..default() });
        centre(panel, duel, p, kit, &theme);
        bar(panel, p, kit, &theme);
    });
}

fn top(panel: &FightPanel) -> f32 {
    if panel.picture.is_some() { TOP } else { LOWER }
}

/// A portrait on a card.
fn lord(
    panel: &FightPanel,
    duel: &Duel,
    p: &mut ChildSpawnerCommands,
    kit: &mut Kit,
    theme: &Theme,
    place: usize,
    node: Node,
) {
    let (Some(one), Some(lord)) = (panel.fight.fighters.get(place), duel.lords.get(place)) else { return };
    let node = Node {
        position_type: PositionType::Absolute,
        top: px(top(panel)),
        width: px(CARD),
        align_items: AlignItems::Center,
        ..Node { left: node.left, right: node.right, ..column(0.0) }
    };
    p.spawn((node, Pickable::IGNORE)).with_children(|p| {
        let face = Token {
            image: panel.faces.get(place).cloned().flatten(),
            frame: Some((theme::OUTLINE, 1.0)),
            ..default()
        };
        token(p, &mut kit.tokens, face, FACE);
        let card = Node { width: percent(100), margin: px(-20).top(), ..default() };
        crate::ui::widgets::panel(p, &kit.fabrics, card).with_children(|p| {
            p.spawn(row(8.0)).with_children(|p| {
                p.spawn(theme.title(one.name.clone(), 23.0));
                spacer(p);
                if !one.stands {
                    let end = if one.life <= 0 { Key::OnTheGround } else { Key::Beaten };
                    p.spawn(theme.text(end, theme::MUTED));
                } else if duel.first == Some(place) && !matches!(panel.fight.stage, Stage::Over { .. }) {
                    p.spawn((row(5.0), Interaction::default(), Tooltip(Key::FirstIfSame.into()))).with_children(|p| {
                        p.spawn(theme.icon("avance", 14.0, theme::TEXT));
                        p.spawn(theme.bold(Key::First, 14.0, theme::TEXT));
                    });
                }
            });
            let words: Vec<&str> = lord.domain.iter().map(String::as_str).chain([lord.arms.as_str()]).collect();
            p.spawn(theme.text(capital(&words.join(", ")), theme::MUTED));
            p.spawn(row(10.0)).with_children(|p| {
                p.spawn(theme.icon("sante", 17.0, theme::TEXT));
                let part = one.life as f32 / one.max_life.max(1) as f32;
                bar_of(p, part, if part < 0.35 { theme::BAD } else { theme::GOOD }, 12.0);
                p.spawn(theme.bold(one.life.to_string(), 15.0, theme::TEXT));
            });
            p.spawn(row(5.0)).with_children(|p| {
                p.spawn((row(5.0), Interaction::default(), Tooltip(Key::Breath.into()))).with_children(|p| {
                    p.spawn(theme.icon("energie", 17.0, theme::TEXT));
                    for i in 0..5 {
                        let node = Node {
                            width: px(15),
                            height: px(15),
                            border: px(2).all(),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        };
                        let fill = if i < one.breath { theme::BREATH } else { Color::NONE };
                        p.spawn((node, BackgroundColor(fill), BorderColor::all(theme::BREATH)));
                    }
                });
                spacer(p);
                let stats =
                    [("marteau", Key::Vigor, lord.vigor), ("main", Key::Dexterity, lord.dexterity), ("oeil", Key::Perception, lord.perception)];
                for (icon, name, value) in stats {
                    p.spawn((row(3.0), Interaction::default(), Tooltip(name.into()))).with_children(|p| {
                        p.spawn(theme.icon(icon, 15.0, theme::TEXT));
                        p.spawn(theme.bold(value.to_string(), 14.0, theme::TEXT));
                    });
                }
            });
        });
    });
}

/// A gauge that takes the room left on its line.
fn bar_of(p: &mut ChildSpawnerCommands, part: f32, color: Color, height: f32) {
    gauge(p, part, color).entry::<Node>().and_modify(move |mut node| {
        (node.flex_grow, node.flex_basis) = (1.0, px(0));
        (node.height, node.align_self) = (px(height), AlignSelf::Center);
    });
}

fn title(panel: &FightPanel, duel: &Duel) -> (String, String) {
    let fight = &panel.fight;
    let rival = || panel.name(1 - duel.mine);
    let blow = |by: usize, action: Action| match action {
        Action::Strike => Key::TheyStrike.with(capital(&panel.name(by))),
        _ => format!("{} : {}", capital(&panel.name(by)), action.rule().name_fr.to_lowercase()),
    };
    match &fight.stage {
        Stage::Challenge { by, .. } if *by == duel.mine => {
            (Key::AChallenge.into(), Key::WaitsForAnswer.with(rival()))
        }
        Stage::Challenge { .. } => (Key::AChallenge.into(), Key::DefiesYou.with(rival())),
        Stage::Choose { .. } => (Key::Turn.with(fight.turn + 1), Key::ChooseInSecret.into()),
        Stage::React { by, on, action, usual, .. } => {
            let usual = usual.map_or_else(String::new, |one| one.rule().name_fr.to_lowercase());
            (blow(*by, *action), Key::OtherwiseThey.with(panel.name(*on)).replacen("{}", &usual, 1))
        }
        Stage::Watch { by, action, .. } => (blow(*by, *action), Key::TheyReact.with(rival())),
        Stage::Over { won, .. } => {
            let stands = |place: usize| fight.fighters.get(place).is_some_and(|one| one.stands);
            let end = match won {
                true => Key::DuelWon,
                false if !stands(duel.mine) => Key::DuelLost,
                false => Key::DuelOver,
            };
            (end.into(), String::new())
        }
        Stage::Offer { .. } | Stage::Continuous => (Key::Turn.with(fight.turn.max(1)), Key::TheyFightAlone.into()),
    }
}

fn centre(panel: &FightPanel, duel: &Duel, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
    let stage = &panel.fight.stage;
    let node = Node {
        position_type: PositionType::Absolute,
        left: px(0),
        right: px(0),
        top: px(top(panel)),
        justify_content: JustifyContent::Center,
        ..default()
    };
    p.spawn((node, Pickable::IGNORE)).with_children(|p| {
        let node = Node { width: px(CENTRE), ..default() };
        crate::ui::widgets::panel(p, &kit.fabrics, node).with_children(|p| {
            let (title, under) = title(panel, duel);
            p.spawn(row(8.0)).with_children(|p| {
                p.spawn(theme.title(title, theme::TITLE));
                spacer(p);
                if !matches!(stage, Stage::Over { .. } | Stage::Continuous) {
                    let ink = if matches!(stage, Stage::React { .. }) { theme::WARN } else { theme::TEXT };
                    p.spawn(theme.icon("sablier", 17.0, ink));
                    p.spawn((theme.bold("", 17.0, ink), Countdown(panel.until)));
                }
            });
            if !under.is_empty() {
                p.spawn(theme.text(under, theme::MUTED));
            }
            let lines = match stage {
                Stage::Challenge { .. } => vec![Key::DuelRule.into()],
                Stage::Over { report, .. } => report.clone(),
                _ if panel.fight.log.is_empty() => vec![Key::HowATurnGoes.into()],
                _ => panel.sentences(LINES),
            };
            let node = Node { padding: px(13).all(), min_height: px(if panel.picture.is_some() { 158 } else { 0 }), ..column(4.0) };
            well(p, node).with_children(|p| {
                for line in lines {
                    p.spawn(theme.text(line, theme::TEXT));
                }
            });
            p.spawn(row(6.0)).with_children(|p| match stage {
                Stage::Challenge { by, .. } if *by == duel.mine => {
                    button(p, theme, ButtonLook::Quiet, None, Key::TakeBack.fr(), 1.0)
                        .insert(panel.says(Choice::Leave));
                }
                Stage::Challenge { .. } => {
                    button(p, theme, ButtonLook::Quiet, None, Key::Refuse.fr(), 1.0).insert(panel.says(Choice::Leave));
                    button(p, theme, ButtonLook::Main, Some("epees"), Key::AcceptDuel.fr(), 1.0)
                        .insert(panel.says(Choice::Turns(true)));
                }
                Stage::Over { .. } => {
                    button(p, theme, ButtonLook::Main, None, Key::Close.fr(), 1.0)
                        .insert(Order::CloseFight(panel.fight.id));
                }
                _ => {}
            });
        });
    });
}

/// What ours can do, at the bottom.
fn bar(panel: &FightPanel, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
    let stage = &panel.fight.stage;
    if !matches!(stage, Stage::Choose { .. } | Stage::React { .. } | Stage::Watch { .. }) {
        return;
    }
    let node = Node {
        position_type: PositionType::Absolute,
        left: px(SIDE),
        right: px(SIDE),
        bottom: px(14),
        min_height: px(128),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_direction: FlexDirection::Row,
        column_gap: px(8),
        ..default()
    };
    let mut bar = crate::ui::widgets::panel(p, &kit.fabrics, node);
    // The panel makes a column of it.
    bar.entry::<Node>().and_modify(|mut node| node.flex_direction = FlexDirection::Row);
    bar.with_children(|p| match stage {
        Stage::Choose { who, .. } => match who.first() {
            Some((by, actions, false)) => {
                for action in actions {
                    let order = Choice::Order { by: *by, action: *action, target: None };
                    act(p, theme, *action).insert(panel.says(order));
                }
            }
            _ => {
                p.spawn(theme.bold(Key::ChoiceMade, 17.0, theme::TEXT));
            }
        },
        Stage::React { on, choices, usual, .. } => {
            for (reaction, odds) in choices {
                let order = Choice::React { on: *on, reaction: *reaction };
                react(p, theme, *reaction, *odds, *usual == Some(*reaction)).insert(panel.says(order));
            }
        }
        _ => {
            p.spawn(theme.bold(Key::NothingToChoose, 17.0, theme::TEXT));
        }
    });
}

fn big<'a>(p: &'a mut ChildSpawnerCommands, edge: Color, node: Node) -> EntityCommands<'a> {
    let node = Node {
        height: px(104),
        flex_grow: 1.0,
        flex_basis: px(0),
        border: px(2).all(),
        padding: px(12).all(),
        justify_content: JustifyContent::Center,
        ..node
    };
    p.spawn((node, BackgroundColor(theme::QUIET), BorderColor::all(edge), Button, Hover(theme::QUIET, theme::LINE)))
}

fn act<'a>(
    p: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    action: Action,
) -> EntityCommands<'a> {
    let mut big = big(p, theme::LINE_STRONG, Node { align_items: AlignItems::Center, ..column(6.0) });
    big.with_children(|p| {
        p.spawn(theme.icon(icon(action), 31.0, theme::TEXT));
        p.spawn(theme.bold(action.rule().name_fr.clone(), 16.0, theme::TEXT));
        p.spawn(theme.text(cost(action), theme::MUTED));
    });
    big
}

/// In the parts of five that the card shows, for someone ordinary.
fn cost(action: Action) -> String {
    let rule = &COMBAT.settings.breath;
    let part = f64::from(rule.base + rule.per_vigor * ORDINARY) / 5.0;
    match (action, f64::from(action.rule().breath) / part) {
        (Action::Flee, _) => Key::BreakOff.into(),
        (Action::Yield, _) => Key::GiveUpDuel.into(),
        (_, back) if back < 0.0 => Key::BreathsBack.with((-back).floor()),
        (_, 0.0) => Key::NoBreath.into(),
        (_, one) if one <= 1.0 => Key::OneBreath.into(),
        (_, cost) => Key::Breaths.with(cost.ceil()),
    }
}

/// The vigour of most people.
const ORDINARY: i32 = 11;

fn react<'a>(
    p: &'a mut ChildSpawnerCommands,
    theme: &Theme,
    reaction: Reaction,
    odds: f32,
    usual: bool,
) -> EntityCommands<'a> {
    let edge = if usual { theme::ACCENT } else { theme::LINE_STRONG };
    let sure = reaction == Reaction::Brace;
    let mut big = big(p, edge, Node { ..column(7.0) });
    big.with_children(|p| {
        p.spawn(row(10.0)).with_children(|p| {
            p.spawn(theme.icon(reaction_icon(reaction), 24.0, theme::TEXT));
            p.spawn(theme.bold(reaction.rule().name_fr.clone(), 16.0, theme::TEXT));
        });
        p.spawn(row(9.0)).with_children(|p| {
            let color = if odds < 0.65 { theme::BAD } else { theme::GOOD };
            bar_of(p, if sure { 1.0 } else { odds }, color, 7.0);
            let words = if sure { Key::Always.into() } else { Key::OutOfTen.with((odds * 10.0).round()) };
            p.spawn(theme.bold(words, 14.0, theme::TEXT));
        });
        p.spawn(theme.text(effect(reaction), theme::MUTED));
    });
    let exact = if sure { Key::Always.into() } else { format!("{:.0}\u{a0}%", odds * 100.0) };
    big.insert(Tooltip(exact));
    big
}
