//! What lies on the map: its buttons at the top left, the people at the bottom.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use shared::grid::GridCell;

use super::alerts::{Alert, Heard, alerts, unheard};
use super::battle::Battles;
use super::facts::{Facts, Person};
use super::{Drawn, Go, Kit, Nav, Region, at, show};
use crate::grid::resources::SelectedHexes;
use crate::state::resources::CurrentOrganization;
use crate::states::{GameView, Overlay};
use crate::ui::resources::{CellState, UnitSelectionState};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::{self, *};

/// Distance from one portrait to the next.
const STEP: f32 = 53.0;
const FACE: Vec2 = vec2(47.0, 54.0);

#[derive(PartialEq)]
pub struct MapButtons {
    /// Something open on the right takes the place of Works and To do.
    pub alone: bool,
    /// Works under way.
    pub todo: usize,
    pub moving: bool,
    /// Takes the place of the buttons until it is read.
    pub alert: Option<Alert>,
}

pub(super) fn update_buttons(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<MapButtons>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    battles: Res<Battles>,
) {
    let shown = battles.now.is_none()
        && *view.get() == GameView::Map && !matches!(overlay.get(), Overlay::Region | Overlay::Events);
    let buttons = shown.then(|| {
        let alerts = alerts(&facts);
        MapButtons {
        alone: matches!(overlay.get(), Overlay::Works | Overlay::Todo),
        todo: facts.tasks().len() + alerts.len(),
        moving: nav.moving,
        alert: unheard(&nav, alerts),
    }});
    show(&mut commands, &mut kit, &drawn, buttons);
}

impl Region for MapButtons {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = &kit.theme;
        if let Some(alert) = self.alert.as_ref().filter(|_| !self.moving) {
            let heard = Heard(alert.worry, alert.count);
            let answers = [Key::GoThere, Key::Later].map(Key::fr);
            p.spawn((at(12.0, 71.0, Node::default()), Pickable::IGNORE)).with_children(|p| {
                let (icon, go) = (alert.icon(), (alert.go.clone(), heard));
                widgets::alert(p, theme, &kit.fabrics, icon, &alert.title, &alert.text, answers, go, heard);
            });
            return;
        }
        p.spawn((at(12.0, 71.0, row(8.0)), Pickable::IGNORE))
            .with_children(|p| {
                for (icon, key, side) in [
                    ("region", Key::Region, Overlay::Region),
                    ("marteau", Key::Works, Overlay::Works),
                    ("liste", Key::Todo, Overlay::Todo),
                ] {
                    if self.alone && side != Overlay::Region {
                        continue;
                    }
                    let mut b = button(p, theme, ButtonLook::Map, Some(icon), key.fr(), 0.0);
                    b.insert(Go::Side(side));
                    if side == Overlay::Todo && self.todo > 0 {
                        b.with_children(|p| {
                            badge(p, theme, self.todo.to_string());
                        });
                    }
                }
                if self.moving {
                    button(
                        p,
                        theme,
                        ButtonLook::Active,
                        Some("bottes"),
                        Key::WhereTo.fr(),
                        0.0,
                    )
                    .insert(Go::Move);
                }
            });
    }
}

#[derive(PartialEq)]
pub struct People {
    /// The building of the chosen cell.
    pub building: Option<Handle<Image>>,
    /// On the chosen cell.
    pub here: Vec<Face>,
    pub around: Vec<Face>,
    pub by_free: bool,
    pub values: bool,
}

#[derive(PartialEq)]
pub struct Face {
    pub id: u64,
    pub name: String,
    pub image: Handle<Image>,
    /// The end of the task; nothing for someone free.
    pub end: Option<String>,
    pub chosen: bool,
    pub player: bool,
    pub mine: bool,
}

pub(super) fn update_people(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<People>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    selected: Res<SelectedHexes>,
    inside: Res<CellState>,
    chosen: Res<UnitSelectionState>,
    center: Res<CurrentOrganization>,
    window: Single<&Window, With<PrimaryWindow>>,
    battles: Res<Battles>,
) {
    let shown = battles.now.is_none()
        && matches!(view.get(), GameView::Map | GameView::Cell)
        && !matches!(overlay.get(), Overlay::Region | Overlay::Events);
    let people = shown.then(|| {
        let cell = inside
            .cell()
            .or(selected.ids.last().map(GridCell::from_hex));
        let from = cell.or(center.last_queried_cell);
        let mut people = facts.everyone();
        people.retain(|person| person.mine || Some(person.cell) == cell);
        people.sort_by_cached_key(|person| {
            let busy = nav.by_free && person.task.is_some();
            let far = from.map_or(0, |from| {
                from.to_hex().unsigned_distance_to(person.cell.to_hex())
            });
            (busy, far, !person.lord, person.name.clone())
        });
        let face = |person: Person| Face {
            id: person.id,
            image: person.face,
            end: person.task.map(|task| task.end),
            chosen: chosen.is_selected(person.id),
            player: person.lord,
            mine: person.mine,
            name: person.first_name,
        };
        // The faces that fit, with « Tous » at the end.
        let room = ((window.width() - 24.0) / STEP) as usize - 2;
        people.truncate(room);
        let (here, around): (Vec<_>, Vec<_>) = people
            .into_iter()
            .partition(|person| Some(person.cell) == cell);
        People {
            building: cell
                .and_then(|cell| facts.building(&cell))
                .and_then(|kind| facts.building_image(kind)),
            here: here.into_iter().map(face).collect(),
            around: around.into_iter().map(face).collect(),
            by_free: nav.by_free,
            values: nav.values,
        }
    });
    show(&mut commands, &mut kit, &drawn, people);
}

impl Region for People {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let bottom = Node {
            position_type: PositionType::Absolute,
            left: px(9),
            bottom: px(8),
            align_items: AlignItems::Start,
            ..row(10.0)
        };
        p.spawn((bottom, Pickable::IGNORE)).with_children(|p| {
            if !self.here.is_empty() {
                p.spawn((column(4.0), Pickable::IGNORE)).with_children(|p| {
                    solid(p, Key::PeopleHere).with_children(|p| {
                        match &self.building {
                            Some(image) => {
                                p.spawn((
                                    ImageNode::new(image.clone()),
                                    Node {
                                        width: px(22),
                                        ..default()
                                    },
                                ));
                            }
                            None => {
                                p.spawn(theme.icon("place", 18.0, Color::WHITE));
                            }
                        }
                        p.spawn(theme.bold(self.here.len().to_string(), 14.0, Color::WHITE));
                    });
                    p.spawn((row(0.0), Pickable::IGNORE)).with_children(|p| {
                        for face in &self.here {
                            self.face(p, kit, &theme, face);
                        }
                    });
                });
            }
            p.spawn((column(4.0), Pickable::IGNORE)).with_children(|p| {
                let (icon, tip) = if self.by_free {
                    ("ok", Key::SortFree)
                } else {
                    ("autour", Key::SortNear)
                };
                solid(p, tip).insert((Button, Go::Sort)).with_children(|p| {
                    p.spawn(theme.icon(icon, 18.0, Color::WHITE));
                    p.spawn(theme.icon("tri", 11.0, Color::WHITE));
                });
                p.spawn((row(0.0), Pickable::IGNORE)).with_children(|p| {
                    for face in &self.around {
                        self.face(p, kit, &theme, face);
                    }
                    token(
                        p,
                        &mut kit.tokens,
                        Token {
                            fill: theme::SOLID,
                            ..default()
                        },
                        FACE,
                    )
                    .insert((
                        Button,
                        Go::Everyone,
                        Pickable::default(),
                        Node {
                            align_self: AlignSelf::Start,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            width: px(FACE.x),
                            height: px(FACE.y),
                            margin: px(3).horizontal(),
                            ..default()
                        },
                    ))
                    .with_child(theme.bold(Key::Everyone, 14.0, Color::WHITE));
                });
            });
        });
    }
}

/// A small dark block on the map.
fn solid<'a>(p: &'a mut ChildSpawnerCommands, tip: Key) -> EntityCommands<'a> {
    p.spawn((
        Node {
            height: px(28),
            align_self: AlignSelf::Start,
            margin: px(3).left(),
            padding: px(10).horizontal(),
            border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
            ..row(9.0)
        },
        BackgroundColor(theme::SOLID),
        Interaction::default(),
        Pickable::default(),
        Tooltip(tip.into()),
    ))
}

impl People {
    fn face(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, face: &Face) {
        p.spawn((
            Button,
            Pickable::default(),
            Go::Person(face.id),
            Tooltip(face.name.clone()),
            Node {
                width: px(STEP),
                align_items: AlignItems::Center,
                ..column(2.0)
            },
        ))
        .with_children(|p| {
            let frame = if face.chosen {
                Some((Color::WHITE, 1.0))
            } else {
                face.player.then_some((theme::ACCENT, 1.0))
            };
            token(
                p,
                &mut kit.tokens,
                Token {
                    image: Some(face.image.clone()),
                    frame,
                    banner: (!face.mine).then_some(theme::MUTED),
                    ..default()
                },
                FACE,
            );
            match &face.end {
                Some(end) => {
                    tag(p, theme, end.clone());
                }
                None => {
                    p.spawn((
                        Node {
                            padding: UiRect::axes(px(5), px(2)),
                            border_radius: BorderRadius::all(px(2)),
                            ..default()
                        },
                        BackgroundColor(theme::GOOD),
                        children![theme.icon("ok", 12.0, theme::ON_ACTIVE)],
                    ));
                }
            }
            if self.values {
                tag(p, theme, face.name.clone());
            }
        });
    }
}
