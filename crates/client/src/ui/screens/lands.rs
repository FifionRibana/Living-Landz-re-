//! The parcels of the domain and how well they are guarded, and what the next rank asks for.

use bevy::prelude::*;
use lightyear::prelude::MessageReceiver;
use shared::goods::stars;
use shared::grid::GridCell;
use shared::people::settings::ADULT_AGE;
use shared::protocol::standing::{ParcelView, StandingMsg};
use shared::territory::{Asked, Condition, Rank, TERRITORY};

use super::alerts::{Alert, Worry};
use super::facts::{Facts, Person, now};
use super::frame::*;
use super::orders::Order;
use super::person::link;
use super::todo::face;
use super::{Go, Kit};
use crate::networking::client::game_client::SendLookAtStanding;
use crate::state::resources::PlayerInfo;
use crate::states::GameView;
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const GUARD: &str = "bouclier";
const COLUMNS: [(Key, f32); 4] =
    [(Key::OneLand, 130.0), (Key::State, 150.0), (Key::GuardAWeek, 175.0), (Key::GuardedFor, 200.0)];

/// As the server last told.
#[derive(Resource, Default)]
pub struct Known(pub StandingMsg);

pub(super) fn receive(
    mut receivers: Query<&mut MessageReceiver<StandingMsg>>,
    mut known: ResMut<Known>,
    mut player: ResMut<PlayerInfo>,
) {
    if let Some(now) = receivers.iter_mut().flat_map(|mut one| one.receive().collect::<Vec<_>>()).last() {
        known.0 = now;
    }
    // It may come before the domain itself.
    let Some(rank) = known.0.0.as_ref().map(|standing| standing.rank) else { return };
    let old = player.organization.as_ref().is_some_and(|domain| Rank::of(domain.organization_type) != rank);
    if old && let Some(domain) = &mut player.organization {
        domain.organization_type = rank.organization();
    }
}

/// What the domain has may have changed since the last time.
pub(super) fn ask(view: Res<State<GameView>>, mut asked: MessageWriter<SendLookAtStanding>) {
    if view.is_changed() && *view.get() == GameView::Domain {
        asked.write(SendLookAtStanding);
    }
}

/// The parcels that nobody guards any more.
pub fn alert(facts: &Facts) -> Option<Alert> {
    let now = now() as f64;
    let parcels = facts.standing.0.0.iter().flat_map(|standing| &standing.parcels);
    let alone: Vec<&ParcelView> = parcels.filter(|one| !one.home && one.kept_until < now).collect();
    let worst = alone.iter().min_by_key(|one| one.condition)?;
    let text = Key::LandState.with(worst.condition);
    Some(Alert::new(Worry::Unguarded, alone.len(), text, Go::Screen(GameView::Domain)))
}

#[derive(PartialEq, Default)]
pub struct Lands {
    pub conditions: Vec<Wish>,
    /// When the domain rises or falls.
    pub rises: Option<String>,
    pub falls: Option<String>,
    pub parcels: Vec<Parcel>,
    pub people: Vec<Person>,
}

/// Something that the next rank asks for, in words.
#[derive(PartialEq)]
pub struct Wish {
    pub icon: &'static str,
    pub name: String,
    pub value: String,
    pub met: bool,
}

#[derive(PartialEq)]
pub struct Parcel {
    pub cell: GridCell,
    pub home: bool,
    pub condition: u8,
    pub hours: f64,
    /// « dans 5 jours », or nothing when nobody guards it.
    pub kept: Option<String>,
    pub contestable: bool,
}

pub fn read(facts: &Facts) -> Lands {
    let Some(standing) = &facts.standing.0.0 else { return default() };
    let now = now() as f64;
    let mut people: Vec<Person> = facts.people().into_iter().filter(can_guard).collect();
    people.sort_by_key(|one| (!guards(one), one.task.is_some(), one.name.clone()));
    let parcel = |one: &ParcelView| Parcel {
        cell: one.cell,
        home: one.home,
        condition: one.condition,
        hours: one.hours,
        kept: (one.kept_until > now).then(|| soon(one.kept_until - now)),
        contestable: one.contestable,
    };
    Lands {
        conditions: standing.conditions.iter().map(|one| wish(one, |kind| facts.building_name(kind))).collect(),
        rises: standing.rises_at.map(|at| soon(at - now)),
        falls: standing.falls_at.map(|at| soon(at - now)),
        parcels: standing.parcels.iter().map(parcel).collect(),
        people,
    }
}

/// « dans 5 jours », from the seconds left.
fn soon(seconds: f64) -> String {
    if seconds <= 0.0 { Key::AnyMoment.into() } else { Key::InTime.with(text::lasting(seconds)) }
}

fn can_guard(one: &Person) -> bool {
    one.mine
        && !one.lord
        && one.state.as_ref().is_some_and(|state| {
            let abed = state.wound.as_ref().is_some_and(|wound| wound.severity.rule().work <= 0.0);
            state.age >= ADULT_AGE as i32 && !abed
        })
}

fn guards(one: &Person) -> bool {
    one.task.as_ref().is_some_and(|task| task.icon == GUARD)
}

pub fn wish(one: &Condition, name: impl Fn(shared::BuildingTypeEnum) -> String) -> Wish {
    let count = Key::OfPeople.with(text::number(one.has as i32)).replacen("{}", &text::number(one.needs as i32), 1);
    let (icon, name, value) = match one.what {
        Asked::People => ("gens", Key::Inhabitants.into(), count),
        Asked::Workshops => ("production", Key::DifferentWorkshops.into(), count),
        Asked::Building(kind) => ("maison", name(kind), String::new()),
    };
    Wish { icon, name, value, met: one.is_met() }
}

impl Lands {
    /// What is there for the next rank, and what is not.
    pub fn conditions(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        for one in &self.conditions {
            let (ink, mark, color) =
                if one.met { (theme::MUTED, "ok", theme::GOOD) } else { (theme::TEXT, "fermer", theme::BAD) };
            p.spawn(row(8.0)).with_children(|p| {
                p.spawn(theme.icon(one.icon, 16.0, ink));
                p.spawn((Node { flex_grow: 1.0, ..default() }, children![theme.text(one.name.clone(), ink)]));
                p.spawn(theme.bold(one.value.clone(), 15.0, ink));
                p.spawn(theme.icon(mark, 15.0, color));
            });
        }
        if let Some(when) = &self.rises {
            p.spawn(theme.bold(Key::NothingMissing.with(when), 15.0, theme::GOOD));
        }
        if let Some(when) = &self.falls {
            p.spawn(theme.bold(Key::FallsSoon.with(when), 15.0, theme::BAD));
        }
    }

    pub fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        columns(p).with_children(|p| {
            main(p).with_children(|p| {
                p.spawn(Node { padding: px(11).left(), ..row(0.0) }).with_children(|p| {
                    for (title, width) in COLUMNS {
                        cell(p, width).with_child(theme.text(title, theme::MUTED));
                    }
                });
                scroll_list(p, "parcels").with_children(|p| {
                    for (i, one) in self.parcels.iter().enumerate() {
                        one.draw(p, &theme, i);
                    }
                });
                let lost = TERRITORY.expansion.condition_lost_per_week;
                p.spawn(theme.text(Key::LandRule.with(lost), theme::MUTED));
            });
            block(p, 400.0).with_children(|p| {
                heading(p, &theme, GUARD, Key::WhoGuards);
                note(p, &theme, Key::GuardsAlone);
                scroll_list(p, "guards").with_children(|p| {
                    for one in &self.people {
                        table_row(p).with_children(|p| {
                            face(p, kit, one);
                            let task = one.task.as_ref().map(|task| task.name.clone());
                            two_lines(p, &theme, one.name.clone(), task.unwrap_or_else(|| one.job_name().into()));
                            if !guards(one) {
                                button(p, &theme, ButtonLook::Quiet, None, Key::StandGuard.fr(), 0.0)
                                    .insert(Order::Guard(one.id));
                            }
                        });
                    }
                });
            });
        });
    }
}

impl Parcel {
    fn draw(&self, p: &mut ChildSpawnerCommands, theme: &Theme, i: usize) {
        let widths = COLUMNS.map(|column| column.1);
        table_row(p).with_children(|p| {
            cell(p, widths[0]).with_children(|p| {
                let name = if self.home { Key::FirstLand.into() } else { Key::LandNumber.with(i + 1) };
                link(p, theme.bold(name, 15.0, theme::TEXT), Go::Cell(self.cell));
            });
            cell(p, widths[1]).with_children(|p| _ = level(p, theme, Scale::State, stars(self.condition.into())));
            if self.home {
                cell(p, widths[2]).with_child(theme.text(Key::AsksNothing, theme::MUTED));
                return;
            }
            let hours = Key::HoursShort.with(self.hours.round());
            cell(p, widths[2]).with_child(theme.text(hours, theme::TEXT));
            let (words, ink) = match &self.kept {
                _ if self.contestable => (Key::MayBeTaken.into(), theme::BAD),
                Some(left) => (left.clone(), theme::TEXT),
                None => (Key::NobodyGuards.into(), theme::BAD),
            };
            cell(p, widths[3]).with_child(theme.text(words, ink));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_told() {
        let asked = Condition { what: Asked::People, has: 74, needs: 200 };
        let told = wish(&asked, |_| String::new());
        assert_eq!((told.value.as_str(), told.met), ("74 sur 200", false));
        assert_eq!(soon(-1.0), "d'un moment à l'autre");
        assert_eq!(soon(4.2 * 86400.0), "dans 5 jours");
        assert_eq!(soon(3000.0), "dans 1 heure");
    }
}
