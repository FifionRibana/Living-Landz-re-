//! Enlarging the domain: the sides where a team may go, who leaves, the posts they set on the map,
//! and what they bring back. The client knows nothing more of the land than what it shows.

use bevy::prelude::*;
use bevy::sprite::Anchor;
use lightyear::prelude::MessageReceiver;
use shared::grid::{GridCell, GridConfig};
use shared::people::settings::ADULT_AGE;
use shared::protocol::survey::{ExpansionMsg, Report, SurveyMsg, TeamView};
use shared::territory::{Stage, TERRITORY, guess, rations};

use super::facts::{Facts, Person, now};
use super::frame::*;
use super::lords::Over;
use super::todo::face;
use super::{Drawn, Group, Kit, Nav, Region, show, works};
use crate::networking::client::game_client::SendSurvey;
use crate::states::{AppState, GameView, Overlay};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const SURVEYING: &str = "surveying";
const MARK: f32 = 34.0;
const LABEL: f32 = 300.0;
/// The atlas has 24 pixels for a metre; on the map these are seen from as far as the houses.
const PIXEL: f32 = 0.5;
/// Over the ground, the trees and the border.
const Z: f32 = 11.0;
const POST: Piece = Piece { at: vec2(2.0, 2.0), size: vec2(36.0, 40.0), foot: 18.0 };
const TEAM: Piece = Piece { at: vec2(91.0, 2.0), size: vec2(105.0, 60.0), foot: 52.5 };

/// A picture of `bornes.png`, and where its foot is along its width.
struct Piece {
    at: Vec2,
    size: Vec2,
    foot: f32,
}

/// As the server last told, and the team being made.
#[derive(Resource, Default)]
pub struct Expansion {
    pub now: ExpansionMsg,
    side: Option<GridCell>,
    /// The first one is the surveyor.
    chosen: Vec<u64>,
}

/// What a click changes.
#[derive(Component, Clone, Copy, PartialEq)]
pub(super) enum Act {
    Side(GridCell),
    /// In or out.
    Toggle(u64),
    Lead(u64),
    Leave,
    Recall,
    Read,
}

pub(super) fn receive(
    mut receivers: Query<&mut MessageReceiver<ExpansionMsg>>,
    mut expansion: ResMut<Expansion>,
) {
    let Some(now) = receivers.iter_mut().flat_map(|mut one| one.receive().collect::<Vec<_>>()).last() else { return };
    if now.team.is_some() {
        expansion.chosen.clear();
    }
    expansion.side = expansion.side.filter(|side| now.sides.contains(side));
    expansion.now = now;
}

fn open(nav: &Nav, overlay: &Overlay) -> bool {
    *overlay == Overlay::Works && nav.at(Group::Works) == works::EXTEND
}

/// What the domain has may have changed since the last time.
pub(super) fn ask(
    nav: Res<Nav>,
    overlay: Res<State<Overlay>>,
    mut was_open: Local<bool>,
    mut asked: MessageWriter<SendSurvey>,
) {
    let open = open(&nav, overlay.get());
    if open && !*was_open {
        asked.write(SendSurvey(SurveyMsg::Look));
    }
    *was_open = open;
}

pub(super) fn act(
    clicked: Query<(&Interaction, &Act), Changed<Interaction>>,
    mut expansion: ResMut<Expansion>,
    mut asked: MessageWriter<SendSurvey>,
) {
    for (interaction, act) in &clicked {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let Expansion { side, chosen, .. } = &mut *expansion;
        match *act {
            Act::Side(cell) => *side = Some(cell),
            Act::Toggle(_) | Act::Lead(_) => change(chosen, *act),
            Act::Leave => {
                if let (Some(side), Some((surveyor, helpers))) = (*side, chosen.split_first()) {
                    asked.write(SendSurvey(SurveyMsg::Leave { side, surveyor: *surveyor, helpers: helpers.to_vec() }));
                }
            }
            Act::Recall => _ = asked.write(SendSurvey(SurveyMsg::Recall)),
            Act::Read => _ = asked.write(SendSurvey(SurveyMsg::Read)),
        }
    }
}

fn change(chosen: &mut Vec<u64>, act: Act) {
    match act {
        Act::Toggle(id) if chosen.contains(&id) => chosen.retain(|one| *one != id),
        Act::Toggle(id) if chosen.len() <= TERRITORY.expansion.helpers_max => chosen.push(id),
        Act::Lead(id) => {
            if let Some(i) = chosen.iter().position(|one| *one == id) {
                chosen[..=i].rotate_right(1);
            }
        }
        _ => {}
    }
}

// ---------- The tab of the works ----------

#[derive(Clone, PartialEq, Default)]
pub struct Extend {
    /// What the domain has and needs. Nothing without a domain.
    pub stage: Option<(Stage, Stage)>,
    pub sides: usize,
    pub side: bool,
    /// It leads to a parcel that a neighbour leaves alone.
    pub weak: bool,
    pub team: Option<Team>,
    pub people: Vec<Candidate>,
    /// Days at least and at most, and rations, for the people chosen.
    pub told: Option<([f64; 2], f64)>,
}

/// Those who are away.
#[derive(Clone, PartialEq)]
pub struct Team {
    /// « Ysolde et trois aides ».
    pub who: String,
    pub left: String,
    pub posts: usize,
    pub food: u32,
}

#[derive(Clone, PartialEq)]
pub struct Candidate {
    pub person: Person,
    pub level: f32,
    /// Their place in the team, the surveyor first.
    pub rank: Option<usize>,
}

pub fn read(facts: &Facts) -> Extend {
    let Expansion { now: told, side, chosen } = &*facts.expansion;
    let skill = facts.game.people.by_slug(SURVEYING).map(|skill| skill.id);
    let mut people: Vec<Candidate> = facts
        .people()
        .into_iter()
        .filter(|one| can_leave(one))
        .map(|person| {
            let skills = person.state.as_ref().map_or(&[][..], |state| &state.skills);
            let level = skills.iter().find(|one| Some(one.skill) == skill).map_or(0.0, |one| one.level);
            let rank = chosen.iter().position(|id| *id == person.id);
            Candidate { person, level, rank }
        })
        .collect();
    people.sort_by(|a, b| b.level.total_cmp(&a.level).then_with(|| a.person.name.cmp(&b.person.name)));
    let team: Vec<&Candidate> = people.iter().filter(|one| one.rank.is_some()).collect();
    let plan = team.iter().find(|one| one.rank == Some(0)).map(|chief| {
        let (level, helpers) = (f64::from(chief.level), team.len() - 1);
        (guess(level, helpers), rations(level, helpers))
    });
    Extend {
        stage: told.stage,
        sides: told.sides.len(),
        side: side.is_some(),
        weak: side.is_some_and(|side| told.weak.contains(&side)),
        team: told.team.as_ref().map(|team| Team {
            who: who(facts, team),
            left: left(team.back[1] - now() as f64),
            posts: team.posts.len(),
            food: team.food.ceil() as u32,
        }),
        people,
        told: plan,
    }
}

/// The lord stays, and children too. Someone in bed can't walk.
fn can_leave(one: &Person) -> bool {
    !one.lord && one.state.as_ref().is_some_and(|state| {
        let abed = state.wound.as_ref().is_some_and(|wound| wound.severity.rule().work <= 0.0);
        state.age >= ADULT_AGE as i32 && !abed
    })
}

fn who(facts: &Facts, team: &TeamView) -> String {
    let chief = team.surveyor.and_then(|id| facts.person(id));
    let chief = chief.map_or_else(|| Key::SomeSurveyors.into(), |one| one.first_name);
    match team.people.len().saturating_sub(1) {
        0 => chief,
        1 => Key::AndOneHelper.with(chief),
        n => Key::AndHelpers.with(chief).replacen("{}", &text::count(n).to_lowercase(), 1),
    }
}

/// « Encore 2 jours, peut-être moins », from the seconds left at most.
fn left(seconds: f64) -> String {
    let (time, one, many) = match seconds {
        s if s >= 86400.0 => (s / 86400.0, Key::DayLeft, Key::DaysLeft),
        s if s >= 3600.0 => (s / 3600.0, Key::HourLeft, Key::HoursLeft),
        s if s > 0.0 => (s / 60.0, Key::MinuteLeft, Key::MinutesLeft),
        _ => return Key::BackSoon.into(),
    };
    if time.ceil() <= 1.0 { one.into() } else { many.with(time.ceil()) }
}

/// « 2,4 », with the comma.
fn decimal(value: f64) -> String {
    value.to_string().replace('.', ",")
}

impl Extend {
    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let Some((has, needed)) = &self.stage else {
            return note(p, &theme, Key::NoDomainToExtend);
        };
        if let Some(team) = &self.team {
            return team.draw(p, &theme);
        }
        p.spawn(theme.title(Key::NextParcel, 23.0));
        for (icon, name, has, needed) in [
            ("gens", Key::InhabitantsNeeded, has.people, needed.people),
            ("maison", Key::DwellingsNeeded, has.dwellings, needed.dwellings),
            ("sablier", Key::DaysNeeded, has.days, needed.days),
        ] {
            fact(p, &theme, Some(icon), name, if needed > 0.0 { format!("{has} / {needed}") } else { has.to_string() });
        }
        if let Some(lacks) = has.lacks(needed) {
            p.spawn(theme.bold(lacks, 15.0, theme::BAD));
            return;
        }
        note(p, &theme, if self.side { Key::SideChosen } else { Key::ChooseSide });
        if self.weak {
            p.spawn(theme.bold(Key::WeakSide, 15.0, theme::TEXT));
        }
        if self.told.is_none() {
            note(p, &theme, Key::ChooseTeam);
        }
        p.spawn(Node { height: px(250), ..column(0.0) }).with_children(|p| {
            scroll_list(p, "surveyors").with_children(|p| {
                for one in &self.people {
                    one.draw(p, kit, &theme);
                }
            });
        });
        if let Some(([least, most], food)) = self.told {
            let days = Key::FromTo.with(decimal(least)).replacen("{}", &decimal(most), 1);
            fact(p, &theme, Some("sablier"), Key::AwayFor, days);
            fact(p, &theme, Some("pain"), Key::RationsTaken, food.to_string());
            if self.side {
                p.spawn(row(0.0)).with_children(|p| {
                    button(p, &theme, ButtonLook::Main, Some("bottes"), Key::SendTeam.fr(), 1.0).insert(Act::Leave);
                });
            }
        }
    }
}

impl Candidate {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let inside = self.rank.is_some();
        line(p, inside, 50.0).insert(Act::Toggle(self.person.id)).with_children(|p| {
            let ink = if inside { theme::GOOD } else { theme::LINE_STRONG };
            p.spawn(theme.icon(if inside { "ok" } else { "plus" }, 17.0, ink));
            face(p, kit, &self.person);
            let level = Key::SurveyingLevel.with(self.level as i32);
            let busy = self.person.task.as_ref().map(|task| task.name.clone());
            two_lines(p, theme, self.person.name.clone(), busy.map_or(level.clone(), |busy| format!("{level}, {busy}")));
            if inside {
                let (look, word) = match self.rank {
                    Some(0) => (ButtonLook::Active, Key::Surveyor),
                    _ => (ButtonLook::Quiet, Key::Helper),
                };
                button(p, theme, look, None, word.fr(), 0.0)
                    .insert((Act::Lead(self.person.id), Tooltip(Key::MakeSurveyor.into())));
            }
        });
    }
}

impl Team {
    fn draw(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(theme.title(Key::TeamAway, 23.0));
        p.spawn(theme.bold(self.who.clone(), 15.0, theme::TEXT));
        p.spawn(theme.text(self.left.clone(), theme::TEXT));
        fact(p, theme, Some("drapeau"), Key::PostsSet, self.posts.to_string());
        fact(p, theme, Some("pain"), Key::RationsLeft, self.food.to_string());
        note(p, theme, Key::RecallRule);
        p.spawn(row(0.0)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, Some("bottes"), Key::RecallTeam.fr(), 1.0).insert(Act::Recall);
        });
    }
}

// ---------- On the map ----------

/// The sides to choose from, or what goes with the team.
#[derive(PartialEq)]
pub struct Marks {
    /// Whether it is chosen, and whether a neighbour leaves this land alone.
    pub sides: Vec<(GridCell, bool, bool)>,
    pub label: Option<(GridCell, String)>,
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Marks>)>,
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
) {
    let Expansion { now: told, side, .. } = &*facts.expansion;
    let map = *view.get() == GameView::Map && *overlay.get() != Overlay::Region;
    let marks = match &told.team {
        Some(team) if map => {
            let words = if team.posts.is_empty() { who(&facts, team) } else { left(team.back[1] - now() as f64) };
            Some(Marks { sides: vec![], label: Some((team.cell, words)) })
        }
        None if map && open(&nav, overlay.get()) && told.stage.is_some_and(|(has, needed)| has.covers(&needed)) => {
            Some(Marks { sides: told.sides.iter().map(|cell| (*cell, Some(*cell) == *side, told.weak.contains(cell))).collect(), label: None })
        }
        _ => None,
    };
    show(&mut commands, &mut kit, &drawn, marks);
}

impl Region for Marks {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        for (cell, chosen, weak) in &self.sides {
            let color = if *weak { theme::GOOD } else { theme::ACCENT };
            let (fill, ink) = if *chosen { (color, theme::ON_ACCENT) } else { (theme::SOLID, color) };
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: px(MARK),
                    height: px(MARK),
                    border: px(3).all(),
                    border_radius: BorderRadius::MAX,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(fill),
                BorderColor::all(color),
                Over(*cell, Vec2::splat(-MARK / 2.0)),
                GlobalZIndex(-1),
                Button,
                Act::Side(*cell),
                children![theme.bold(if *weak { "!" } else { "?" }, 17.0, ink)],
            ));
        }
        if let Some((cell, words)) = &self.label {
            let node = Node {
                position_type: PositionType::Absolute,
                width: px(LABEL),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            };
            p.spawn((node, Over(*cell, vec2(-LABEL / 2.0, 8.0)), GlobalZIndex(-1), Pickable::IGNORE))
                .with_children(|p| _ = tag(p, &theme, words.clone()).insert(Pickable::IGNORE));
        }
    }
}

#[derive(Component)]
pub(super) struct Painted;

/// The posts, the dashes between them and the team. They stay until the report is read.
pub(super) fn paint(
    mut commands: Commands,
    expansion: Res<Expansion>,
    grid: Res<GridConfig>,
    assets: Res<AssetServer>,
    old: Query<Entity, With<Painted>>,
    mut last: Local<(Vec<GridCell>, Option<GridCell>)>,
) {
    let told = &expansion.now;
    let posts = match (&told.team, &told.report) {
        (Some(team), _) => team.posts.clone(),
        (None, Some(Report::Done { posts, .. })) => posts.clone(),
        _ => Vec::new(),
    };
    let wanted = (posts, told.team.as_ref().map(|team| team.cell));
    // Nothing is left either after the player has come back to the title.
    let gone = old.is_empty() && !(wanted.0.is_empty() && wanted.1.is_none());
    if *last == wanted && !gone {
        return;
    }
    old.iter().for_each(|entity| commands.entity(entity).despawn());
    let center = |cell: &GridCell| grid.layout.hex_to_world_pos(cell.to_hex());
    let atlas: Handle<Image> = assets.load("sprites/bornes.png");
    let mut put = |piece: &Piece, at: Vec2, z: f32| {
        let Piece { at: corner, size, foot } = *piece;
        commands.spawn((
            Painted,
            Sprite {
                image: atlas.clone(),
                rect: Some(Rect::from_corners(corner, corner + size)),
                custom_size: Some(size * PIXEL),
                ..default()
            },
            Anchor(vec2(foot / size.x - 0.5, -0.5)),
            Transform::from_translation(at.extend(z)),
            DespawnOnExit(AppState::InGame),
        ));
    };
    for post in &wanted.0 {
        put(&POST, center(post), Z + 0.2);
    }
    if let Some(cell) = &wanted.1 {
        // Beside the post they have just set.
        let beside = if wanted.0.is_empty() { Vec2::ZERO } else { vec2(0.0, TEAM.size.y * PIXEL * 0.8) };
        put(&TEAM, center(cell) + beside, Z + 0.3);
    }
    for pair in wanted.0.windows(2) {
        let (a, b) = (center(&pair[0]), center(&pair[1]));
        // Where a limit was already there, they set no post.
        if pair[0].to_hex().unsigned_distance_to(pair[1].to_hex()) > 2 {
            continue;
        }
        for i in 0..4 {
            commands.spawn((
                Painted,
                Sprite::from_color(theme::ACCENT, vec2(a.distance(b) / 7.0, 4.0)),
                Transform::from_translation(a.lerp(b, (i as f32 + 0.5) / 4.0).extend(Z))
                    .with_rotation(Quat::from_rotation_z((b - a).to_angle())),
                DespawnOnExit(AppState::InGame),
            ));
        }
    }
    *last = wanted;
}

// ---------- The report ----------

/// What the team says once it is back.
#[derive(Clone, PartialEq)]
pub struct Told {
    pub icon: &'static str,
    pub title: String,
    pub lines: Vec<String>,
}

pub fn told(report: &Report, tree: impl Fn(i16) -> Option<String>) -> Told {
    let (icon, title, lines) = match report {
        Report::Done { cells, wood, water, trees, .. } => {
            let mut land = Key::ParcelCells.with(cells);
            let parts = [(wood, Key::OfWood), (water, Key::OfWater)];
            let parts: Vec<String> = parts.iter().filter(|(n, _)| **n > 0).map(|(n, key)| key.with(n)).collect();
            if !parts.is_empty() {
                land = format!("{land} : {}", parts.join(", "));
            }
            let kinds = trees.as_ref().and_then(|ids| text::list(ids.iter().filter_map(|id| tree(*id))));
            let more = match (trees, kinds) {
                (None, _) => Some(Key::SurveyorTooYoung.into()),
                (_, kinds) => kinds.map(|kinds| Key::TreesThere.with(kinds)),
            };
            ("ok", Key::ParcelYours, [Some(land), more].into_iter().flatten().collect())
        }
        Report::Taken { by, .. } => {
            let whose = by.as_ref().map_or_else(|| Key::LandOfAnother.into(), |by| Key::LandOf.with(by));
            ("alerte", Key::ParcelTaken, vec![whose, Key::HalfTheFood.into()])
        }
        Report::Recalled => ("bottes", Key::TeamRecalled, vec![Key::NothingKept.into()]),
        Report::Lost => ("alerte", Key::TeamLost, vec![Key::NobodyToGoOn.into(), Key::NothingKept.into()]),
    };
    Told { icon, title: title.into(), lines }
}

pub(super) fn tell(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Told>)>,
    facts: Facts,
    view: Res<State<GameView>>,
) {
    let report = facts.expansion.now.report.as_ref().filter(|_| *view.get() == GameView::Map);
    let words = report.map(|report| told(report, |id| facts.game.tree_name(id, super::facts::FRENCH)));
    show(&mut commands, &mut kit, &drawn, words);
}

impl Region for Told {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let over = Node {
            position_type: PositionType::Absolute,
            top: px(76),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        };
        p.spawn((over, Pickable::IGNORE)).with_children(|p| {
            panel(p, &kit.fabrics, Node { width: px(400), ..default() }).with_children(|p| {
                p.spawn(row(10.0)).with_children(|p| {
                    p.spawn(theme.icon(self.icon, 24.0, theme::ACCENT));
                    p.spawn(theme.title(self.title.clone(), 23.0));
                });
                for words in &self.lines {
                    p.spawn(theme.text(words.clone(), theme::TEXT));
                }
                p.spawn(row(0.0)).with_children(|p| {
                    button(p, &theme, ButtonLook::Main, None, Key::ReportRead.fr(), 1.0).insert(Act::Read);
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_chosen_is_the_surveyor_until_told_otherwise() {
        let mut team = Vec::new();
        for id in 1..=12 {
            change(&mut team, Act::Toggle(id));
        }
        assert_eq!(team, (1..=9).collect::<Vec<_>>(), "a surveyor and eight helpers");
        change(&mut team, Act::Lead(3));
        assert_eq!(team[..4], [3, 1, 2, 4]);
        change(&mut team, Act::Toggle(3));
        assert_eq!(team[0], 1);
        change(&mut team, Act::Lead(99));
        assert_eq!(team.len(), 8);
    }

    #[test]
    fn the_time_left_is_never_exact() {
        assert_eq!(left(2.3 * 86400.0), "Encore 3 jours, peut-être moins");
        assert_eq!(left(86400.0), "Encore un jour, peut-être moins");
        assert_eq!(left(7000.0), "Encore 2 heures, peut-être moins");
        assert_eq!(left(-5.0), "L'équipe devrait bientôt rentrer");
    }

    #[test]
    fn a_report_says_what_the_surveyor_could_see() {
        let done = |trees| Report::Done { posts: vec![], cells: 92, wood: 32, water: 0, trees };
        let names = |id: i16| Some(if id == 1 { "Chêne" } else { "Hêtre" }.to_string());
        assert_eq!(told(&done(Some(vec![1, 2])), names).lines, ["92 cases : 32 de bois", "On y trouve : Chêne et hêtre"]);
        assert_eq!(told(&done(Some(vec![])), names).lines, ["92 cases : 32 de bois"]);
        assert_eq!(told(&done(None), names).lines.len(), 2);
        let taken = Report::Taken { by: Some("Bois-Clair".into()), at: GridCell { q: 0, r: 0 } };
        assert!(told(&taken, names).lines[0].contains("Bois-Clair"));
    }
}
