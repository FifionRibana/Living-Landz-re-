//! The sheet of the chosen person, just above the people.

use bevy::prelude::*;
use shared::people::StressLevel;

use super::facts::{Facts, Person};
use super::frame::fact;
use super::orders::Order;
use super::outlook::{self, State as How, Told, value};
use super::sheet::time_left;
use super::{Drawn, Go, Kit, Nav, Region, show};
use crate::states::{GameView, Overlay};
use crate::ui::resources::UnitSelectionState;
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

#[derive(PartialEq)]
pub struct PersonSheet {
    pub person: Person,
    /// Chosen along with this one.
    pub others: usize,
    pub moving: bool,
    pub can_found: bool,
    /// Their wheel, and what they know best.
    pub pieces: Vec<Piece>,
    pub best: Vec<(String, i32)>,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<PersonSheet>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    chosen: Res<UnitSelectionState>,
) {
    let shown = matches!(view.get(), GameView::Map | GameView::Cell)
        && !matches!(overlay.get(), Overlay::Region | Overlay::Events);
    let person = chosen.primary().filter(|_| shown);
    let sheet = person
        .and_then(|id| facts.person(id))
        .map(|person| PersonSheet {
            pieces: person.state.as_ref().map_or(vec![], |state| {
                outlook::pieces(&facts.game, state, state.on_wheel(&facts.game.people))
            }),
            best: person.state.as_ref().map_or(vec![], |state| {
                let mut skills = state.skills.clone();
                // The skills of the wheel only.
                skills.retain(|one| {
                    facts
                        .game
                        .people
                        .skills
                        .get(&one.skill)
                        .is_some_and(|s| s.family.is_some())
                });
                skills.sort_by(|a, b| b.level.total_cmp(&a.level));
                skills
                    .iter()
                    .take(3)
                    .map(|s| (facts.skill(s.skill), s.level as i32))
                    .collect()
            }),
            others: chosen.count() - 1,
            moving: nav.moving,
            can_found: person.lord && facts.player.organization.is_none(),
            person,
        });
    show(&mut commands, &mut kit, &drawn, sheet);
}

impl Region for PersonSheet {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let place = Node {
            position_type: PositionType::Absolute,
            left: px(12),
            bottom: px(122),
            width: px(330),
            ..default()
        };
        panel(p, &kit.fabrics, place).with_children(|p| {
            identity(p, kit, &theme, &self.person, self.others);
            task(p, &theme, &self.person);
            p.spawn(row(18.0)).with_children(|p| {
                let none = || (Key::Unknown.into(), false);
                let (energy, stress, happiness) = match self.person.state.as_deref() {
                    Some(state) => (
                        (state.energy.to_string(), state.tired),
                        (
                            state.stress.value.to_string(),
                            state.level >= StressLevel::Worn,
                        ),
                        (
                            state.happiness.value.to_string(),
                            state.happiness.value < 50,
                        ),
                    ),
                    None => (none(), none(), none()),
                };
                let why = |title: Key, told: fn(&How) -> &Told| match self.person.state.as_deref() {
                    Some(state) => format!("{}\n{}", title.fr(), told(state).why),
                    None => title.into(),
                };
                let wound = self.person.state.as_deref().and_then(|state| state.wound.as_ref());
                let (health, hurt) = match (wound, &self.person.state) {
                    (Some(wound), _) => (format!("{}\n{}", wound.name, wound.more), (wound.severity.rule().name_fr.clone(), true)),
                    (None, Some(_)) => (Key::NotWounded.into(), (Key::GoodHealth.into(), false)),
                    (None, None) => (Key::Health.into(), none()),
                };
                for (icon, tip, (number, bad)) in [
                    ("sante", health, hurt),
                    ("energie", Key::Energy.into(), energy),
                    (
                        "stress",
                        why(Key::StressLevel, |state| &state.stress),
                        stress,
                    ),
                    (
                        "joie",
                        why(Key::Happiness, |state| &state.happiness),
                        happiness,
                    ),
                ] {
                    p.spawn((row(11.0), Interaction::default(), Tooltip(tip)))
                        .with_children(|p| {
                            p.spawn(theme.icon(icon, 16.0, theme::TEXT));
                            value(p, &theme, number, bad);
                        });
                }
            });
            p.spawn(row(14.0)).with_children(|p| {
                wheel(
                    p,
                    &mut kit.wheels,
                    &theme,
                    &self.pieces,
                    118.0,
                    None::<fn(usize) -> Go>,
                );
                p.spawn(Node {
                    flex_basis: px(0),
                    flex_grow: 1.0,
                    ..column(4.0)
                })
                .with_children(|p| {
                    if self.best.is_empty() {
                        p.spawn(theme.text(Key::NotYetKnown, theme::MUTED));
                    }
                    for (name, level) in &self.best {
                        fact(p, &theme, None, name.clone(), level.to_string());
                    }
                });
            });
            if self.can_found {
                p.spawn(row(0.0)).with_children(|p| {
                    let word = Key::FoundHamlet.fr();
                    button(p, &theme, ButtonLook::Quiet, Some("drapeau"), word, 1.0)
                        .insert(Order::Found);
                });
            }
            p.spawn(row(6.0)).with_children(|p| {
                if !self.person.mine {
                    return;
                }
                let look = if self.moving {
                    ButtonLook::Active
                } else {
                    ButtonLook::Main
                };
                button(p, &theme, look, None, Key::MoveTo.fr(), 1.3).insert(Go::Move);
                button(p, &theme, ButtonLook::Quiet, None, Key::Find.fr(), 1.0)
                    .insert(Go::Cell(self.person.cell));
            });
        });
    }
}

fn identity(
    p: &mut ChildSpawnerCommands,
    kit: &mut Kit,
    theme: &Theme,
    person: &Person,
    others: usize,
) {
    p.spawn(row(11.0)).with_children(|p| {
        let face = Token {
            image: Some(person.face.clone()),
            frame: person.lord.then_some((theme::ACCENT, 1.0)),
            ..default()
        };
        token(p, &mut kit.tokens, face, vec2(47.0, 54.0));
        p.spawn(Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            ..column(-2.0)
        })
        .with_children(|p| {
            link(
                p,
                theme.title(person.first_name.clone(), theme::TITLE),
                Go::Detail(person.id),
            );
            p.spawn(row(8.0)).with_children(|p| {
                link(
                    p,
                    theme.text(person.job_name(), theme::MUTED),
                    Go::Read(super::pages::Subject::Job(person.job)),
                );
                if others > 0 {
                    p.spawn(theme.bold(Key::AndOthers.with(others), 14.0, theme::ACCENT));
                }
            });
        });
        close_button(p, theme).insert(Go::ClosePeople);
    });
}

/// A name that can be clicked, on its dotted line.
pub fn link(p: &mut ChildSpawnerCommands, words: theme::Words, go: Go) {
    // The row keeps the line as short as the words, in a column too.
    p.spawn(row(0.0)).with_child((
        Button,
        go,
        Node {
            border: px(1).bottom(),
            ..default()
        },
        BorderColor::all(theme::LINE_STRONG),
        children![(words, TextLayout::new_with_no_wrap())],
    ));
}

/// What the person does, or that they do nothing.
pub fn task(p: &mut ChildSpawnerCommands, theme: &Theme, person: &Person) {
    let Some(task) = &person.task else {
        p.spawn(theme.text(Key::NoTask, theme::MUTED));
        return;
    };
    p.spawn(Node {
        justify_content: JustifyContent::SpaceBetween,
        ..row(6.0)
    })
    .with_children(|p| {
        p.spawn(theme.bold(task.name.clone(), 15.0, theme::TEXT));
        time_left(p, theme, &task.end);
    });
    gauge(p, task.done as f32 / 100.0, theme::GOOD);
}
