//! Asked when an order goes to tired people, or when they refuse it.

use bevy::prelude::*;

use shared::Manner;
use shared::protocol::messages::{OrderQuestionMsg, TendFieldsMsg};
use shared::protocol::standing::GuardLandMsg;

use super::frame::*;
use super::orders::Order;
use super::{Drawn, Kit, Region, show};
use crate::networking::client::game_client::*;
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

const WIDTH: f32 = 470.0;

/// The last work ordered, and what the server asks about it.
#[derive(Resource, Default)]
pub struct Question {
    pub work: Option<Work>,
    pub asked: Option<OrderQuestionMsg>,
}

#[derive(Clone)]
pub enum Work {
    Craft(SendActionCraftResource),
    Gather(SendActionHarvestResource),
    Train(SendActionTrainUnit),
    Tend(SendTendFields),
    Guard(SendGuardLand),
}

impl Work {
    pub fn given(mut self, how: Manner) -> Self {
        let (Self::Craft(SendActionCraftResource { manner, .. })
        | Self::Gather(SendActionHarvestResource { manner, .. })
        | Self::Train(SendActionTrainUnit { manner, .. })
        | Self::Tend(SendTendFields(TendFieldsMsg { manner, .. }))
        | Self::Guard(SendGuardLand(GuardLandMsg { manner, .. }))) = &mut self;
        *manner = how;
        self
    }
}

#[derive(PartialEq)]
pub struct Asked(pub OrderQuestionMsg);

pub(super) fn update(
    mut commands: Commands,
    mut kit: Kit,
    drawn: Query<(Entity, &Drawn<Asked>)>,
    question: Res<Question>,
) {
    show(&mut commands, &mut kit, &drawn, question.asked.clone().map(Asked));
}

impl Region for Asked {
    fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit) {
        let theme = kit.theme.clone();
        let refused = self.0.refused;
        let (title, effect, now) = if refused {
            (Key::TheyRefuse, Key::InsistingCosts, (Key::Insist, Manner::Insist))
        } else {
            (Key::TheyAreTired, Key::WithoutRest, (Key::AtOnce, Manner::Now))
        };
        let node = Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: vh(26),
            width: px(WIDTH),
            margin: px(-WIDTH / 2.0).left(),
            ..default()
        };
        panel(p, &kit.fabrics, node).insert(GlobalZIndex(20)).with_children(|p| {
            p.spawn(theme.title(title, theme::TITLE));
            rule(p);
            for line in &self.0.lines {
                p.spawn(theme.text(line, theme::TEXT));
            }
            note(p, &theme, effect);
            p.spawn(row(6.0)).with_children(|p| {
                button(p, &theme, ButtonLook::Quiet, None, Key::Back.fr(), 1.0).insert(Order::GiveUp);
                button(p, &theme, ButtonLook::Quiet, None, now.0.fr(), 1.0)
                    .insert(Order::Answer(now.1));
                button(p, &theme, ButtonLook::Main, None, Key::RestFirst.fr(), 1.4)
                    .insert(Order::Answer(Manner::AfterRest));
            });
        });
    }
}
