//! The lords of the other players in sight: a portrait over the map, and a line in the sheet of their
//! cell, from where ours can defy them.

use bevy::prelude::*;
use shared::grid::{GridCell, GridConfig};
use shared::protocol::combat::{BATTLE_REACH, ChallengeMsg};
use shared::protocol::components::{LordLook, LordPosition, OwnedByPlayer};

use super::battle::Battles;
use super::facts::Facts;
use super::frame::spacer;
use super::orders::Order;
use super::sheet::slot;
use super::{Drawn, Go, Kit, Region, show};
use crate::camera::MainCamera;
use crate::state::resources::PlayerInfo;
use crate::states::{GameView, Overlay};
use crate::ui::text::Key;
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const FACE: Vec2 = vec2(41.0, 47.0);
const WIDTH: f32 = 130.0;

/// As the server last told, in the order of their players.
#[derive(Resource, Default, Clone, PartialEq)]
pub struct Lords(pub Vec<Lord>);

#[derive(Clone, PartialEq)]
pub struct Lord {
    pub player: u64,
    pub look: LordLook,
    pub cell: GridCell,
}

/// A lord on the map.
#[derive(Clone, PartialEq)]
pub struct Sign {
    pub name: String,
    pub face: Handle<Image>,
    pub cell: GridCell,
    /// How many others are drawn on the same cell, under this one.
    pub rank: usize,
}

#[derive(PartialEq)]
pub struct Signs(pub Vec<Sign>);

/// Stays over its cell when the map moves, its corner at this distance from the middle.
#[derive(Component)]
pub(super) struct Over(pub GridCell, pub Vec2);

/// A lord in the sheet of their cell.
#[derive(Clone, PartialEq)]
pub struct Visitor {
    pub player: u64,
    pub name: String,
    pub face: Handle<Image>,
    /// Ours is close enough to defy them, and to call them to battle.
    pub near: bool,
    pub in_reach: bool,
}

pub(super) fn follow(
    seen: Query<(&OwnedByPlayer, &LordPosition, &LordLook)>,
    player: Res<PlayerInfo>,
    mut lords: ResMut<Lords>,
) {
    let me = player.lord.as_ref().and_then(|lord| lord.player_id);
    let others = seen.iter().filter(|(owner, ..)| Some(owner.0) != me);
    let mut now: Vec<Lord> = others
        .map(|(owner, at, look)| Lord {
            player: owner.0,
            look: look.clone(),
            cell: GridCell { q: at.cell_q, r: at.cell_r },
        })
        .collect();
    now.sort_by_key(|lord| lord.player);
    now.dedup_by_key(|lord| lord.player);
    lords.set_if_neq(Lords(now));
}

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Signs>)>,
    facts: Facts,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    battles: Res<Battles>,
) {
    let shown = battles.now.is_none() && *view.get() == GameView::Map && *overlay.get() != Overlay::Region;
    let signs = (shown && !facts.lords.0.is_empty()).then(|| {
        let lords = &facts.lords.0;
        let sign = |(i, lord): (usize, &Lord)| Sign {
            name: lord.look.name.clone(),
            face: facts.face_of(&lord.look.face),
            cell: lord.cell,
            rank: lords[..i].iter().filter(|other| other.cell == lord.cell).count(),
        };
        Signs(lords.iter().enumerate().map(sign).collect())
    });
    show(&mut commands, &mut kit, &drawn, signs);
}

pub(super) fn place(
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    grid: Res<GridConfig>,
    mut signs: Query<(&Over, &mut Node)>,
) {
    for (Over(cell, shift), mut node) in &mut signs {
        let at = grid.layout.hex_to_world_pos(cell.to_hex());
        let Ok(at) = camera.0.world_to_viewport(camera.1, at.extend(0.0)) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        let (left, top) = (px(at.x + shift.x), px(at.y + shift.y));
        if (node.left, node.top, node.display) != (left, top, Display::Flex) {
            (node.left, node.top, node.display) = (left, top, Display::Flex);
        }
    }
}

impl Region for Signs {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        for sign in &self.0 {
            let node = Node {
                position_type: PositionType::Absolute,
                width: px(WIDTH),
                align_items: AlignItems::Center,
                display: Display::None,
                ..column(1.0)
            };
            // Under every panel.
            let shift = vec2(sign.rank as f32 * FACE.x - WIDTH / 2.0, -FACE.y / 2.0);
            p.spawn((node, Over(sign.cell, shift), GlobalZIndex(-1), Pickable::IGNORE)).with_children(|p| {
                let face =
                    Token { image: Some(sign.face.clone()), frame: Some((theme::ACCENT, 1.0)), ..default() };
                token(p, &mut kit.tokens, face, FACE).insert((Button, Go::Cell(sign.cell), Pickable::default()));
                tag(p, &theme, sign.name.clone());
            });
        }
    }
}

pub fn read(facts: &Facts, cell: &GridCell) -> Vec<Visitor> {
    let ours = facts.player.lord.as_ref().map(|lord| lord.current_cell);
    let within = |reach: i32| ours.is_some_and(|ours| ours.to_hex().unsigned_distance_to(cell.to_hex()) as i32 <= reach);
    let (near, in_reach) = (within(1), within(BATTLE_REACH));
    let here = facts.lords.0.iter().filter(|lord| lord.cell == *cell);
    here.map(|lord| Visitor {
        player: lord.player,
        name: lord.look.name.clone(),
        face: facts.face_of(&lord.look.face),
        near,
        in_reach,
    })
    .collect()
}

impl Visitor {
    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        slot(p, theme, None, |p| {
            token(p, &mut kit.tokens, Token { image: Some(self.face.clone()), ..default() }, vec2(31.0, 36.0));
            p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(-1.0) }).with_children(|p| {
                p.spawn(theme.bold(self.name.clone(), 15.0, theme::TEXT));
                p.spawn(theme.text(if self.in_reach { Key::Lord } else { Key::TooFarToDefy }, theme::MUTED));
            });
            spacer(p);
            if self.near {
                let asked = ChallengeMsg { player_id: self.player, battle: false };
                button(p, theme, ButtonLook::Quiet, Some("epees"), Key::Defy.fr(), 0.0)
                    .insert((Order::Challenge(asked), Tooltip(Key::DuelRule.into())));
            }
            if self.in_reach {
                let asked = ChallengeMsg { player_id: self.player, battle: true };
                button(p, theme, ButtonLook::Quiet, Some("drapeau"), Key::Battle.fr(), 0.0)
                    .insert((Order::Challenge(asked), Tooltip(Key::BattleRule.into())));
            }
        });
    }
}
