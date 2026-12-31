//! What is under way, and who is free.

use bevy::prelude::*;

use super::alerts::{Alert, Heard, alerts};
use super::facts::{Facts, Person, Task};
use super::frame::*;
use super::sheet::{end_now, list, time_left};
use super::{Drawn, Go, Group, Kit, Nav, Region, show};
use crate::states::Overlay;
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

#[derive(PartialEq)]
pub struct Todo {
    pub tab: usize,
    pub alerts: Vec<Alert>,
    pub tasks: Vec<Task>,
    pub people: Vec<Person>,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Todo>)>,
    facts: Facts,
    nav: Res<Nav>,
    overlay: Res<State<Overlay>>,
) {
    let todo = (*overlay.get() == Overlay::Todo).then(|| Todo {
        tab: nav.at(Group::Todo),
        alerts: alerts(&facts),
        tasks: facts.tasks(),
        people: facts.people(),
    });
    show(&mut commands, &mut kit, &drawn, todo);
}

impl Region for Todo {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        side(p, kit).with_children(|p| {
            p.spawn(row(0.0)).with_children(|p| {
                for (i, icon, word, count) in [
                    (0, "liste", Key::Todo, self.alerts.len() + self.tasks.len()),
                    (1, "gens", Key::People, self.people.len()),
                ] {
                    let look = if i == self.tab {
                        ButtonLook::Active
                    } else {
                        ButtonLook::Quiet
                    };
                    let word = format!("{}  {count}", word.fr());
                    button(p, &theme, look, Some(icon), &word, 1.0).insert(Go::Tab(Group::Todo, i));
                }
                close_button(p, &theme).insert(Go::Side(Overlay::Todo));
            });
            if self.tab == 0 {
                self.alerts.iter().for_each(|alert| alert_line(p, &theme, alert));
                if self.alerts.is_empty() && self.tasks.is_empty() {
                    note(p, &theme, Key::NothingToDo);
                }
                list(p, "tasks", 420, |p| {
                    for task in &self.tasks {
                        line(p, false, 50.0)
                            .insert(Go::Cell(task.cell))
                            .with_children(|p| task_line(p, kit, &theme, task));
                    }
                });
                note(p, &theme, Key::TouchToAdd);
            } else {
                list(p, "todo people", 420, |p| {
                    for person in &self.people {
                        line(p, false, 50.0)
                            .insert(Go::Person(person.id))
                            .with_children(|p| {
                                face(p, kit, person);
                                two_lines(p, &theme, person.first_name.clone(), person.job_name());
                                state(p, &theme, person);
                            });
                    }
                });
            }
        });
    }
}

/// What happens; touching it leads there.
fn alert_line(p: &mut ChildSpawnerCommands, theme: &Theme, alert: &Alert) {
    let mut drawn = line(p, false, 50.0);
    // As high as its words.
    drawn.entry::<Node>().and_modify(|mut node| {
        node.min_height = node.height;
        node.height = auto();
        node.padding.top = px(4);
        node.padding.bottom = px(6);
    });
    drawn.insert((alert.go.clone(), Heard(alert.worry, alert.count))).with_children(|p| {
        p.spawn(theme.icon(alert.icon(), 20.0, theme::BAD));
        p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(0.0) }).with_children(|p| {
            p.spawn(theme.bold(alert.title.clone(), 15.0, theme::BAD));
            p.spawn(theme.text(alert.text.clone(), theme::MUTED));
        });
    });
}

/// Its name and place, the people on it, when it ends.
fn task_line(p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, task: &Task) {
    p.spawn(theme.icon(task.icon, 20.0, theme::TEXT));
    two_lines(p, theme, task.name.clone(), task.place.clone());
    time_left(p, theme, &task.end);
    for (_, image) in task.people.iter().take(3) {
        let token_of = Token {
            image: Some(image.clone()),
            ..default()
        };
        token(p, &mut kit.tokens, token_of, vec2(32.0, 37.0));
    }
    end_now(p, theme, task);
}

pub fn face(p: &mut ChildSpawnerCommands, kit: &mut Kit, person: &Person) {
    let face = Token {
        image: Some(person.face.clone()),
        frame: person.lord.then_some((theme::ACCENT, 1.0)),
        ..default()
    };
    token(p, &mut kit.tokens, face, vec2(35.0, 40.0));
}

/// Free, or when they will be.
pub fn state(p: &mut ChildSpawnerCommands, theme: &Theme, person: &Person) {
    match &person.task {
        Some(task) => time_left(p, theme, &task.end),
        None => {
            p.spawn((
                Node {
                    padding: UiRect::axes(px(8), px(2)),
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(theme::GOOD),
                children![theme.bold(Key::Free, 14.0, theme::ON_ACTIVE)],
            ));
        }
    }
}
