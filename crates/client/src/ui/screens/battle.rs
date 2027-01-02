//! A battle, on the map where it happens: our groups and their orders on the left, who should act
//! first at the top, what the last turn did, and every group over its cells. The server says
//! everything: what is expected is a forecast, and nothing tells what the others choose.

use bevy::prelude::*;
use lightyear::prelude::MessageReceiver;
use shared::combat::{COMBAT, Cover, GroupEvent, GroupOrder, GroupWhat, Reaction};
use shared::grid::{GridCell, GridConfig};
use shared::protocol::combat::{BattleMsg, BattleStage, Choice, FightChoiceMsg, GroupView, Troop, TroopsMsg};

use super::facts::Facts;
use super::fight::{Countdown, capital, effect, reaction_icon};
use super::frame::spacer;
use super::lords::Over;
use super::orders::Order;
use super::{Drawn, Kit, Region, at, show};
use crate::camera::MainCamera;
use crate::grid::systems::Layer;
use crate::states::{AppState, GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const WIDTH: f32 = 390.0;
const LOG: f32 = 374.0;
/// Lines of the last turn on screen.
const LINES: usize = 9;
const SIGN: Vec2 = vec2(42.0, 47.0);
const ENEMY: Color = Color::srgb(0.84, 0.22, 0.17);
/// Cells of a battle: over what stands on the ground.
const CELLS_Z: f32 = 0.16;

/// Our groups, in their order.
const COLORS: [Color; 6] = [
    Color::srgb(0.95, 0.76, 0.31),
    Color::srgb(0.49, 0.72, 0.94),
    Color::srgb(0.90, 0.56, 0.95),
    Color::srgb(0.58, 0.87, 0.64),
    Color::WHITE,
    Color::srgb(1.0, 0.66, 0.42),
];

/// The groups of the player, as the server last told.
#[derive(Resource, Default, Clone, PartialEq)]
pub struct Troops(pub Vec<Troop>);

#[derive(Resource, Default)]
pub struct Battles {
    /// With when it was told.
    pub now: Option<(BattleMsg, f32)>,
    /// The group that the next order is for.
    chosen: usize,
    /// The one that the map was last turned to.
    seen: Option<u64>,
}

/// Chooses the group that the next order is for.
#[derive(Component)]
pub struct Pick(usize);

/// The cells and the arrow of a battle.
#[derive(Component)]
pub struct Painted;

#[derive(PartialEq)]
pub struct BattlePanel {
    pub battle: BattleMsg,
    /// Of each group, if its officer has one.
    pub faces: Vec<Option<Handle<Image>>>,
    pub chosen: usize,
    pub until: f32,
    /// The map is shown, and the groups on it.
    pub map: bool,
}

pub(super) fn receive(
    mut battles: Query<&mut MessageReceiver<BattleMsg>>,
    mut troops: Query<&mut MessageReceiver<TroopsMsg>>,
    time: Res<Time>,
    mut ours: ResMut<Troops>,
    mut now: ResMut<Battles>,
    grid: Res<GridConfig>,
    mut view: ResMut<NextState<GameView>>,
    mut overlay: ResMut<NextState<Overlay>>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
) {
    for msg in troops.iter_mut().flat_map(|mut receiver| receiver.receive().collect::<Vec<_>>()) {
        ours.0 = msg.0;
    }
    for msg in battles.iter_mut().flat_map(|mut receiver| receiver.receive().collect::<Vec<_>>()) {
        let begun = matches!(msg.stage, BattleStage::Choose { .. } | BattleStage::React { .. } | BattleStage::Watch { .. });
        if begun && now.seen != Some(msg.id) {
            // Turns wait for nobody: the player sees it at once.
            now.seen = Some(msg.id);
            view.set(GameView::Map);
            overlay.set(Overlay::None);
            let cell = msg.groups.iter().find_map(|one| one.ours.is_some().then(|| one.cells.first().copied())?);
            let center = grid.layout.hex_to_world_pos(cell.unwrap_or(msg.cell).to_hex());
            camera.translation = center.extend(camera.translation.z);
        }
        match msg.stage {
            BattleStage::React { on, .. } => now.chosen = on,
            _ if msg.groups.get(now.chosen).is_none_or(|one| !can_choose(one)) => {
                now.chosen = msg.groups.iter().position(can_choose).unwrap_or(now.chosen);
            }
            _ => {}
        }
        now.now = Some((msg, time.elapsed_secs()));
    }
}

fn can_choose(one: &GroupView) -> bool {
    one.active && one.ours.as_ref().is_some_and(|ours| !ours.allowed.is_empty())
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<BattlePanel>)>,
    clicked: Query<(&Interaction, &Pick), Changed<Interaction>>,
    facts: Facts,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    mut battles: ResMut<Battles>,
) {
    for (interaction, pick) in &clicked {
        if *interaction == Interaction::Pressed {
            battles.chosen = pick.0;
        }
    }
    let panel = battles.now.as_ref().map(|(battle, at)| {
        let seconds = match battle.stage {
            BattleStage::Challenge { seconds }
            | BattleStage::Choose { seconds, .. }
            | BattleStage::React { seconds, .. }
            | BattleStage::Watch { seconds, .. } => seconds,
            BattleStage::Over { .. } => 0.0,
        };
        BattlePanel {
            faces: battle.groups.iter().map(|one| one.face.as_ref().map(|face| facts.face_of(face))).collect(),
            chosen: battles.chosen,
            until: at + seconds,
            map: *view.get() == GameView::Map && *overlay.get() != Overlay::Region,
            battle: battle.clone(),
        }
    });
    show(&mut commands, &mut kit, &drawn, panel);
}

/// The cells of each group, and where the chosen one goes.
pub(super) fn paint(
    mut commands: Commands,
    battles: Res<Battles>,
    grid: Res<GridConfig>,
    old: Query<Entity, With<Painted>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    if !battles.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((battle, _)) = &battles.now else { return };
    if matches!(battle.stage, BattleStage::Challenge { .. }) {
        return;
    }
    let groups = battle.groups.iter().enumerate().filter(|(_, one)| one.active);
    let cells = groups.flat_map(|(i, one)| {
        let alpha = if i == battles.chosen { 0.75 } else { 0.5 };
        one.cells.iter().map(move |cell| (*cell, color(battle, i).with_alpha(alpha)))
    });
    if let Some(Layer { mesh, at }) = Layer::new(&grid, cells.collect(), CELLS_Z) {
        commands.spawn((
            Painted,
            Mesh2d(meshes.add(mesh)),
            MeshMaterial2d(materials.add(Layer::material())),
            Transform::from_translation(at),
            DespawnOnExit(AppState::InGame),
        ));
    }
    let heart = |i: usize| {
        let cell = battle.groups.get(i).filter(|one| one.active)?.cells.first()?;
        Some(grid.layout.hex_to_world_pos(cell.to_hex()))
    };
    let order = battle.groups.get(battles.chosen).and_then(|one| one.ours.as_ref());
    let order = order.filter(|ours| aims(ours.order) && !matches!(battle.stage, BattleStage::Over { .. }));
    let (Some(from), Some(to)) = (heart(battles.chosen), order.and_then(|ours| heart(ours.target?))) else { return };
    let way = to - from;
    let length = way.length();
    if length < 1.0 {
        return;
    }
    let turn = Quat::from_rotation_z(way.to_angle());
    // Black under white, from one sign to the other.
    for (color, width, more, z) in [(Color::BLACK, 9.0, 3.0, 0.17), (Color::WHITE, 5.0, 0.0, 0.18)] {
        let material = materials.add(ColorMaterial::from(color));
        let (first, last) = (20.0f32.min(length * 0.3), (length - 22.0).max(length * 0.6));
        let middle = from + way / length * ((first + last) / 2.0);
        let line = Rectangle::new(last - first + more, width);
        let head = Triangle2d::new(vec2(13.0 + more, 0.0), vec2(-2.0 - more, 9.0 + more), vec2(-2.0 - more, -9.0 - more));
        let tip = from + way / length * last;
        for (mesh, at) in [(meshes.add(line), middle), (meshes.add(head), tip)] {
            commands.spawn((
                Painted,
                Mesh2d(mesh),
                MeshMaterial2d(material.clone()),
                Transform::from_translation(at.extend(z)).with_rotation(turn),
                DespawnOnExit(AppState::InGame),
            ));
        }
    }
}

/// Our groups each have theirs, in their order; the others are red, or grey when nobody knows them.
fn color(battle: &BattleMsg, i: usize) -> Color {
    let group = &battle.groups[i];
    if group.side != battle.mine {
        return if group.count.is_some() { ENEMY } else { Color::srgb(0.35, 0.37, 0.39) };
    }
    let rank = battle.groups[..i].iter().filter(|one| one.side == battle.mine).count();
    COLORS[rank % COLORS.len()]
}

/// An order that goes toward someone.
fn aims(order: GroupOrder) -> bool {
    matches!(order, GroupOrder::Charge | GroupOrder::Flank | GroupOrder::Shoot)
}

pub fn order_icon(order: GroupOrder) -> &'static str {
    match order {
        GroupOrder::Charge => "avance",
        GroupOrder::Hold => "bouclier",
        GroupOrder::Flank => "flanc",
        GroupOrder::Shoot => "arc",
        GroupOrder::Withdraw => "recul",
    }
}

fn kind_icon(group: &GroupView) -> &'static str {
    use shared::combat::GroupKind::*;
    match group.kind {
        Some(Archers) => order_icon(GroupOrder::Shoot),
        Some(Cavalry) => "cheval",
        Some(Spears) => "lance",
        Some(Infantry) => "epees",
        None => "oeil",
    }
}

fn kind_name(group: &GroupView) -> String {
    match group.kind {
        Some(shared::combat::GroupKind::Infantry) if group.shields => Key::Shields.into(),
        Some(kind) => kind.rule().name_fr.clone(),
        None => Key::Unknown.into(),
    }
}

/// « de Bo », « d'Ana ».
fn of(name: &str) -> String {
    let vowel = name.chars().next().is_some_and(|first| "AEIOUYÉÈÊÂÎHaeiouyéh".contains(first));
    if vowel { format!("d'{name}") } else { format!("de {name}") }
}

/// What the rules do with a cover, and nothing more.
fn what_it_does(cover: &Cover) -> String {
    let mut words = Vec::new();
    if cover.hides {
        words.push(Key::HidesThere.into());
    }
    if let Some((reach, damage)) = cover.damage_near {
        words.push(Key::StrongerNear.with(format!("{:.0}", (damage - 1.0) * 100.0)).replacen("{}", &reach.to_string(), 1));
    }
    if let Some((reach, _)) = cover.morale_near {
        words.push(Key::BraverNear.with(reach));
    }
    if cover.reach > 0 {
        words.push(Key::ShootsFurther.into());
    }
    if cover.stops_charge {
        words.push(Key::StopsCharge.into());
    }
    if cover.slow > 1.0 {
        words.push(Key::SlowThere.into());
    } else if cover.slow < 1.0 {
        words.push(Key::FastThere.into());
    }
    if words.is_empty() { Key::OpenThere.into() } else { capital(&words.join(", ")) }
}

fn cover_icon(slug: &str) -> &'static str {
    match slug {
        "plain" => "pousse",
        "forest" => "arbre",
        "road" => "route",
        "water" => "eau",
        "field" => "epi",
        "forge" => "enclume",
        "cult" => "cloche",
        "watchtower" => "tour",
        "warehouse" => "stock",
        "iceHouse" => "gel",
        "stable" => "cheval",
        "market" => "etal",
        _ => "maison",
    }
}

impl BattlePanel {
    fn says(&self, choice: Choice) -> Order {
        Order::Fight(FightChoiceMsg { id: self.battle.id, choice })
    }

    fn name(&self, i: usize) -> String {
        let name = self.battle.groups.get(i).map_or("", |one| &one.name);
        if name.is_empty() { Key::SomeoneHidden.into() } else { name.into() }
    }

    fn enemy(&self) -> &str {
        &self.battle.sides[usize::from(1 - self.battle.mine)]
    }

    /// An order of the chosen group against this enemy: the one it has, if it goes toward someone.
    fn aim(&self, target: usize) -> Option<Order> {
        let ours = self.battle.groups.get(self.chosen)?.ours.as_ref()?;
        let order = if aims(ours.order) { ours.order } else { GroupOrder::Charge };
        let able = ours.allowed.contains(&order);
        able.then(|| self.says(Choice::Group { group: self.chosen, order, target: Some(target) }))
    }

    fn sentence(&self, event: &GroupEvent) -> Option<String> {
        let name = |place: Option<usize>| place.map_or_else(String::new, |place| self.name(place));
        let lost = match event.what.lost() {
            None | Some(0) => Key::NoLoss.into(),
            Some(1) => Key::OneLoss.into(),
            Some(lost) => Key::Losses.with(lost),
        };
        let order = match event.what {
            GroupWhat::Move { order } => order.rule().name_fr.to_lowercase(),
            _ => String::new(),
        };
        let words = event.what.sentence()?.replace("{a}", &name(event.by)).replace("{d}", &name(event.on));
        Some(capital(&words.replace("{x}", Key::TheOfficer.fr()).replace("{o}", &order).replace("{n}", &lost)))
    }

    /// The people that a group lost in the last turn.
    fn lost(&self, i: usize) -> u32 {
        let hit = |event: &&GroupEvent| {
            let whose = if matches!(event.what, GroupWhat::Return { .. }) { event.by } else { event.on };
            whose == Some(i)
        };
        self.battle.log.iter().filter(hit).filter_map(|event| event.what.lost()).sum()
    }

    /// A portrait, or the sign of what they are on a red ground.
    fn sign<'a>(&self, p: &'a mut ChildSpawnerCommands, kit: &mut Kit, i: usize, size: Vec2) -> EntityCommands<'a> {
        let (group, theme) = (&self.battle.groups[i], kit.theme.clone());
        let ink = color(&self.battle, i);
        let face = self.faces.get(i).cloned().flatten();
        let ours = group.side == self.battle.mine;
        let (fill, mark) = if ours { (theme::SOLID, ink) } else { (ink, Color::WHITE) };
        let frame = Some((ink, 1.0)).filter(|_| ours);
        let bare = face.is_none();
        let mut sign = token(p, &mut kit.tokens, Token { image: face, fill, frame, ..default() }, size);
        if bare {
            sign.with_children(|p| {
                p.spawn(theme.icon(kind_icon(group), size.x * 0.5, mark));
            });
        }
        sign
    }

    /// Every group over its cells.
    fn signs(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        for (i, group) in self.battle.groups.iter().enumerate().filter(|(_, one)| one.active) {
            let Some(cell) = group.cells.first() else { continue };
            let node = Node {
                position_type: PositionType::Absolute,
                width: px(SIGN.x),
                align_items: AlignItems::Center,
                display: Display::None,
                ..column(0.0)
            };
            let over = Over(*cell, -SIGN / 2.0);
            p.spawn((node, over, GlobalZIndex(-1), Pickable::IGNORE)).with_children(|p| {
                let mut sign = self.sign(p, kit, i, SIGN);
                sign.insert((Button, Pickable::default()));
                if group.ours.is_some() {
                    sign.insert((Pick(i), Tooltip(capital(&group.name))));
                } else if let Some(order) = self.aim(i) {
                    sign.insert((order, Tooltip(Key::AimAt.into())));
                }
                let count = group.count.map_or("?".into(), |count| count.to_string());
                tag(p, theme, count).entry::<Node>().and_modify(|mut node| node.margin = px(-13).top());
                let lost = self.lost(i);
                if lost > 0 {
                    let node = Node { position_type: PositionType::Absolute, top: px(-15), ..default() };
                    p.spawn((node, Pickable::IGNORE)).with_children(|p| {
                        badge(p, theme, format!("−{lost}"));
                    });
                }
            });
        }
    }

    /// Who should act first: what is known, without the dice.
    fn likely(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let node = Node {
            min_height: px(70),
            padding: UiRect::axes(px(13), px(7)),
            border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
            ..row(8.0)
        };
        let node = at(WIDTH + 26.0, 71.0, node);
        let told = (Interaction::default(), Tooltip(Key::LikelyIsNotSure.into()));
        p.spawn((node, BackgroundColor(theme::SOLID), GlobalZIndex(19), told)).with_children(|p| {
            p.spawn((Node { width: px(66), ..default() }, children![theme.bold(Key::LikelyOrder, 14.0, theme::TEXT)]));
            for (i, quick) in &self.battle.order {
                p.spawn(Node { align_items: AlignItems::Center, ..column(1.0) }).with_children(|p| {
                    self.sign(p, kit, *i, vec2(35.0, 40.0));
                    p.spawn(theme.bold(format!("{quick:.0}"), 13.0, theme::TEXT));
                });
            }
        });
    }

    fn log(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let Some(turn) = self.battle.log.first().map(|event| event.turn) else { return };
        let said: Vec<(&GroupEvent, String)> =
            self.battle.log.iter().filter_map(|event| Some((event, self.sentence(event)?))).collect();
        let node = Node {
            position_type: PositionType::Absolute,
            right: px(12),
            bottom: px(10),
            width: px(LOG),
            ..default()
        };
        panel(p, &kit.fabrics, node).insert(GlobalZIndex(19)).with_children(|p| {
            p.spawn(theme.bold(Key::AtTurn.with(turn), 14.0, theme::MUTED));
            for (event, words) in &said[said.len().saturating_sub(LINES)..] {
                let whose = if matches!(event.what, GroupWhat::Return { .. }) { event.by } else { event.on.or(event.by) };
                let ours = whose.and_then(|i| self.battle.groups.get(i)).is_some_and(|one| one.side == self.battle.mine);
                // Against us, or against them.
                let ink = if ours { theme::BAD } else { theme::GOOD };
                let icon = match event.what {
                    GroupWhat::Move { order } => order_icon(order),
                    GroupWhat::Rout => "fuite",
                    GroupWhat::Rally => "drapeau",
                    GroupWhat::Officer | GroupWhat::Commander => "sante",
                    _ => "epees",
                };
                let quiet = matches!(event.what, GroupWhat::Move { .. } | GroupWhat::Rally);
                p.spawn(row(9.0)).with_children(|p| {
                    p.spawn(theme.icon(icon, 15.0, if quiet { theme::MUTED } else { ink }));
                    p.spawn((
                        Node { flex_grow: 1.0, flex_basis: px(0), ..default() },
                        children![theme.text(words.clone(), theme::TEXT)],
                    ));
                    if let Some(lost) = event.what.lost().filter(|lost| *lost > 0) {
                        p.spawn(theme.bold(format!("−{lost}"), 14.0, ink));
                    }
                });
            }
        });
    }

    fn title(&self) -> (String, String) {
        let enemy = self.enemy();
        // Raiders are several, a lord is one.
        let title = match enemy.starts_with("Les ") {
            true => Key::TheyCome.with(enemy),
            false => Key::BattleAgainst.with(enemy),
        };
        let turn = Key::TurnOf.with(self.battle.turn + 1).replacen("{}", &COMBAT.groups.max_turns.to_string(), 1);
        let under = match &self.battle.stage {
            BattleStage::Challenge { .. } if self.battle.mine == 0 => Key::WaitsForAnswer.with(enemy),
            BattleStage::Challenge { .. } => Key::CallsYouToBattle.with(enemy),
            BattleStage::Choose { .. } => format!("{turn}. {}", Key::AllChooseAtOnce.fr()),
            BattleStage::React { by, on, order, .. } => {
                let blow = format!("{} : {}", capital(&self.name(*by)), order.rule().name_fr.to_lowercase());
                format!("{blow}. {}", Key::WhatDoes.with(self.name(*on)))
            }
            BattleStage::Watch { by, .. } => Key::TheyReactTo.with(capital(&self.name(*by))),
            BattleStage::Over { .. } => String::new(),
        };
        match &self.battle.stage {
            BattleStage::Over { won: true, .. } => (Key::BattleWon.into(), under),
            BattleStage::Over { .. } => (Key::BattleOver.into(), under),
            _ => (title, under),
        }
    }

    /// Turns already played.
    fn played(&self) -> u32 {
        let playing = matches!(self.battle.stage, BattleStage::React { .. } | BattleStage::Watch { .. });
        self.battle.turn.saturating_sub(playing.into())
    }

    fn turns(&self, p: &mut ChildSpawnerCommands) {
        let played = self.played();
        p.spawn(Node { flex_shrink: 0.0, ..row(5.0) }).with_children(|p| {
            for i in 0..COMBAT.groups.max_turns {
                let (fill, edge) = match i {
                    _ if i < played => (theme::ACCENT, theme::ACCENT),
                    _ if i == played => (Color::NONE, Color::WHITE),
                    _ => (Color::NONE, theme::ACCENT),
                };
                let node = Node { height: px(6), flex_grow: 1.0, border: px(1).all(), ..default() };
                p.spawn((node, BackgroundColor(fill), BorderColor::all(edge)));
            }
        });
    }

    fn line(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, i: usize) {
        let group = &self.battle.groups[i];
        let Some(ours) = &group.ours else { return };
        let lit = i == self.chosen && group.active;
        let rest = if lit { theme::LINE } else { Color::NONE };
        let node = Node {
            height: px(46),
            flex_shrink: 0.0,
            border: px(5).left(),
            padding: px(8).horizontal(),
            ..row(9.0)
        };
        let courage = Key::Courage.with(format!("{:.0}", ours.morale));
        let mut line = p.spawn((
            node,
            Button,
            Pick(i),
            Hover(rest, theme::LINE),
            Tooltip(courage),
            BackgroundColor(rest),
            BorderColor::all(color(&self.battle, i)),
        ));
        line.with_children(|p| {
            self.sign(p, kit, i, vec2(33.0, 38.0));
            p.spawn(Node { width: px(134), flex_shrink: 0.0, ..column(-2.0) }).with_children(|p| {
                p.spawn(theme.bold(capital(&group.name), 15.0, if group.active { theme::TEXT } else { theme::MUTED }));
                let under = match group {
                    one if !one.active => Key::Gone.into(),
                    one if one.routs => Key::InRout.into(),
                    one if !one.officer => Key::NoOfficer.into(),
                    one => kind_name(one),
                };
                p.spawn(theme.text(under, if group.routs || !group.officer { theme::BAD } else { theme::MUTED }));
            });
            let count = group.count.unwrap_or(0);
            let part = count as f32 / group.first.max(1) as f32;
            let ink = if part < 0.5 { theme::BAD } else { theme::GOOD };
            p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(0.0) }).with_children(|p| {
                gauge(p, part, ink).entry::<Node>().and_modify(|mut node| node.height = px(8));
            });
            let number = Node { width: px(25), justify_content: JustifyContent::End, ..default() };
            p.spawn((number, children![theme.bold(count.to_string(), 16.0, theme::TEXT)]));
            // Dimmed as long as it is only what they are used to.
            p.spawn(theme.icon(order_icon(ours.order), 18.0, if ours.chosen { theme::TEXT } else { theme::MUTED }));
            if group.lord {
                p.spawn(theme.icon("couronne", 15.0, theme::ACCENT));
            }
        });
    }

    /// What the chosen group can do, and where it stands.
    fn orders(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let Some(group) = self.battle.groups.get(self.chosen) else { return };
        let Some(ours) = &group.ours else { return };
        p.spawn(Node { flex_shrink: 0.0, ..row(5.0) }).with_children(|p| {
            use GroupOrder::*;
            for order in [Charge, Hold, Flank, Shoot, Withdraw] {
                let able = ours.allowed.contains(&order);
                let look = if able && ours.order == order { ButtonLook::Active } else { ButtonLook::Quiet };
                let (rest, over, edge, ink) = look.colors(theme);
                let ink = if able { ink } else { theme::LINE_STRONG };
                let node = Node {
                    height: px(54),
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border: px(1).all(),
                    border_radius: BorderRadius::all(px(theme::BUTTON_RADIUS)),
                    ..column(4.0)
                };
                let mut button = p.spawn((node, BackgroundColor(rest), BorderColor::all(edge)));
                if able {
                    let target = ours.target.filter(|_| aims(order));
                    let said = self.says(Choice::Group { group: self.chosen, order, target });
                    button.insert((Button, Hover(rest, over), said, Tooltip(order.rule().help_fr.clone())));
                }
                button.with_children(|p| {
                    p.spawn(theme.icon(order_icon(order), 19.0, ink));
                    p.spawn(theme.bold(order.rule().name_fr.clone(), 14.0, ink));
                });
            }
        });
        p.spawn(theme.text(ours.order.rule().help_fr.clone(), theme::TEXT));
        let whom = ours.target.map_or_else(|| Key::TheNearest.into(), |target| self.name(target));
        // Always a line there: what is under must not move when the order changes.
        let aimed = if aims(ours.order) { Key::Against.with(whom) } else { Key::NobodyAimed.into() };
        p.spawn(theme.text(format!("{aimed} {}", Key::TouchToAim.fr()), theme::MUTED));
        self.beside(p, theme, group, ours.risk);
        self.cover(p, theme, group);
    }

    /// Our lord can fight with them: the risk is told before.
    fn beside(&self, p: &mut ChildSpawnerCommands, theme: &Theme, group: &GroupView, risk: f32) {
        if !self.battle.lord_able {
            p.spawn(theme.text(Key::LordCannotFight, theme::MUTED));
            return;
        }
        let wanted = Some(self.chosen).filter(|_| !group.lord);
        let node = Node { min_height: px(theme::TARGET), flex_shrink: 0.0, ..row(11.0) };
        p.spawn((node, Button, self.says(Choice::Beside(wanted)), Tooltip(Key::BesideEffect.into()))).with_children(|p| {
            let node = Node {
                width: px(24),
                height: px(24),
                border: px(2).all(),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(2)),
                ..default()
            };
            let fill = if group.lord { theme::ACTIVE } else { Color::NONE };
            p.spawn((node, BackgroundColor(fill), BorderColor::all(theme::ACTIVE))).with_children(|p| {
                if group.lord {
                    p.spawn(theme.icon("ok", 16.0, theme::ON_ACTIVE));
                }
            });
            p.spawn(column(-1.0)).with_children(|p| {
                p.spawn(theme.text(Key::FightBeside.with(of(&group.name)), theme::TEXT));
                let ink = if risk >= 0.2 { theme::WARN } else { theme::MUTED };
                p.spawn(theme.text(Key::RiskOfWound.with(format!("{:.0}", risk * 100.0)), ink));
            });
        });
    }

    fn cover(&self, p: &mut ChildSpawnerCommands, theme: &Theme, group: &GroupView) {
        let Some(cell) = group.cells.first() else { return };
        let slug = self.battle.ground.iter().find(|(at, _)| at == cell).map_or("plain", |(_, slug)| slug);
        let Some(cover) = COMBAT.cover(slug) else { return };
        well(p, Node { padding: px(11).all(), flex_shrink: 0.0, ..column(4.0) }).with_children(|p| {
            p.spawn(row(9.0)).with_children(|p| {
                p.spawn(theme.icon(cover_icon(slug), 18.0, theme::TEXT));
                p.spawn(theme.bold(cover.name_fr.clone(), 15.0, theme::TEXT));
                spacer(p);
                p.spawn((row(8.0), Interaction::default(), Tooltip(Key::CoverEffect.into()))).with_children(|p| {
                    p.spawn(theme.icon("bouclier", 15.0, theme::TEXT));
                    p.spawn(Node { width: px(54), ..default() }).with_children(|p| {
                        gauge(p, cover.cover as f32, theme::GOOD).entry::<Node>().and_modify(|mut node| {
                            (node.width, node.align_self) = (percent(100), AlignSelf::Center);
                        });
                    });
                    p.spawn(theme.bold(format!("{:.0}\u{a0}%", cover.cover * 100.0), 15.0, theme::TEXT));
                });
            });
            p.spawn(theme.text(what_it_does(cover), theme::MUTED));
        });
    }

    fn reactions(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let BattleStage::React { on, choices, usual, .. } = &self.battle.stage else { return };
        for (reaction, odds) in choices {
            let look = if *usual == Some(*reaction) { ButtonLook::Main } else { ButtonLook::Quiet };
            let words = match reaction {
                Reaction::Brace => format!("{}, {}", reaction.rule().name_fr, Key::Always.fr()),
                _ => format!("{}, {:.0}\u{a0}%", reaction.rule().name_fr, odds * 100.0),
            };
            let order = Choice::React { on: *on, reaction: *reaction };
            p.spawn(Node { flex_shrink: 0.0, ..row(0.0) }).with_children(|p| {
                button(p, theme, look, Some(reaction_icon(*reaction)), &words, 1.0)
                    .insert((self.says(order), Tooltip(effect(*reaction).into())));
            });
        }
        if let Some(usual) = usual {
            p.spawn(theme.text(Key::WithoutChoice.with(usual.rule().name_fr.to_lowercase()), theme::MUTED));
        }
    }

    fn bottom(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(Node { flex_shrink: 0.0, ..row(7.0) }).with_children(|p| match &self.battle.stage {
            BattleStage::Challenge { .. } if self.battle.mine == 0 => {
                button(p, theme, ButtonLook::Quiet, None, Key::CallOff.fr(), 1.0).insert(self.says(Choice::Leave));
            }
            BattleStage::Challenge { .. } => {
                button(p, theme, ButtonLook::Quiet, None, Key::Refuse.fr(), 1.0).insert(self.says(Choice::Leave));
                button(p, theme, ButtonLook::Main, Some("epees"), Key::AcceptBattle.fr(), 1.6)
                    .insert(self.says(Choice::Turns(true)));
            }
            BattleStage::Choose { ready: false, .. } => {
                button(p, theme, ButtonLook::Main, None, Key::Ready.fr(), 1.0).insert(self.says(Choice::Ready));
            }
            BattleStage::Choose { .. } => {
                p.spawn(theme.text(Key::OrdersGiven, theme::MUTED));
            }
            BattleStage::Over { .. } => {
                button(p, theme, ButtonLook::Main, None, Key::Close.fr(), 1.0)
                    .insert(Order::CloseFight(self.battle.id));
            }
            BattleStage::React { .. } | BattleStage::Watch { .. } => {}
        });
    }
}

impl Region for BattlePanel {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let stage = &self.battle.stage;
        let goes_on = !matches!(stage, BattleStage::Challenge { .. } | BattleStage::Over { .. });
        if self.map && !matches!(stage, BattleStage::Challenge { .. }) {
            self.signs(p, kit, &theme);
        }
        if self.map && goes_on {
            self.likely(p, kit, &theme);
        }
        if goes_on {
            self.log(p, kit, &theme);
        }
        let node = at(12.0, 71.0, Node { bottom: if goes_on { px(10) } else { auto() }, width: px(WIDTH), ..default() });
        panel(p, &kit.fabrics, node).insert(GlobalZIndex(19)).with_children(|p| {
            let (title, under) = self.title();
            p.spawn(row(8.0)).with_children(|p| {
                p.spawn(theme.title(title, theme::TITLE));
                spacer(p);
                if !matches!(stage, BattleStage::Over { .. }) {
                    let ink = if matches!(stage, BattleStage::React { .. }) { theme::WARN } else { theme::TEXT };
                    p.spawn(theme.icon("sablier", 17.0, ink));
                    p.spawn((theme.bold("", 17.0, ink), Countdown(self.until)));
                }
            });
            if !under.is_empty() {
                p.spawn(theme.text(under, theme::MUTED));
            }
            if goes_on {
                self.turns(p);
            }
            for i in 0..self.battle.groups.len() {
                self.line(p, kit, &theme, i);
            }
            match stage {
                BattleStage::Choose { ready: false, .. } => self.orders(p, &theme),
                BattleStage::React { .. } => self.reactions(p, &theme),
                BattleStage::Challenge { .. } => {
                    p.spawn(theme.text(Key::BattleRule, theme::TEXT));
                }
                BattleStage::Over { report, .. } => {
                    for line in report {
                        p.spawn(theme.text(line.clone(), theme::TEXT));
                    }
                }
                _ => {}
            }
            if goes_on {
                spacer(p);
            }
            self.bottom(p, &theme);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_says_what_the_rules_do_with_it() {
        let words = |slug| what_it_does(COMBAT.cover(slug).unwrap());
        assert_eq!(words("plain"), Key::OpenThere.fr());
        assert!(words("forest").contains("double") && words("forge").contains("15"));
        assert!(words("watchtower").contains("plus loin"), "{}", words("watchtower"));
    }

    #[test]
    fn names_are_joined_as_they_are_said() {
        assert_eq!([of("Odon"), of("Maël")], ["d'Odon", "de Maël"]);
    }
}
