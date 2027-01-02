//! What people and beasts do when nobody chooses for them. They have the same actions as the
//! players, no more.

use super::*;

impl Fighter {
    /// What they do without thinking: the best against an ordinary opponent of their level.
    pub(super) fn natural_habit(&self) -> Reaction {
        let ordinary = Fighter {
            stats: crate::people::Stats::all(AVERAGE),
            damage: ORDINARY_DAMAGE,
            ..self.clone()
        };
        let blow = power(&ordinary, Action::Strike, false);
        let cost = |reaction: &Reaction| {
            let odds = odds(&ordinary, self, Action::Strike, *reaction, 0);
            expected(blow, odds, self, *reaction) + f64::from(reaction.rule().breath) * BREATH_WORTH
        };
        let known = self.reactions.iter().copied().filter(|reaction| *reaction != Reaction::Counter);
        known.min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap_or(Reaction::Brace)
    }

    /// The reaction that goes by itself, among those they can have.
    pub fn usual(&self, choices: &[Reaction]) -> Option<Reaction> {
        [self.habit, Reaction::Brace]
            .into_iter()
            .find(|reaction| choices.contains(reaction))
            .or(choices.last().copied())
    }
}

impl Fight {
    /// Whom they go for: the weakest, or for a pack the one already attacked.
    pub(super) fn prey(&self, i: usize) -> Option<usize> {
        let one = &self.fighters[i];
        if one.posture == Posture::Protector
            && let Some(attacker) = one.protects.and_then(|ward| self.attacker_of(ward))
        {
            return Some(attacker);
        }
        let pack = foe_of(one).is_some_and(|foe| foe.pack);
        let worth = |j: &usize| (if pack { self.struck[*j] } else { 0 }, self.fighters[*j].health());
        self.enemies(i).min_by(|a, b| {
            let (a, b) = (worth(a), worth(b));
            b.0.cmp(&a.0).then(a.1.total_cmp(&b.1))
        })
    }

    /// The last one who struck someone, if they still stand.
    fn attacker_of(&self, ward: usize) -> Option<usize> {
        let struck = |event: &&Event| event.on == Some(ward) && matches!(event.what, What::Strike(_) | What::Miss);
        let attacker = self.log.iter().rev().find(struck)?.by?;
        self.enemies(ward).find(|enemy| *enemy == attacker)
    }

    /// The order of someone who received none. It draws from the dice: to be called once a turn,
    /// one fighter after the other.
    pub fn habit(&mut self, i: usize) -> Order {
        let target = self.prey(i);
        let one = &self.fighters[i];
        let (foe, posture) = (foe_of(one), one.posture.rule());
        let (allowed, health) = (one.allowed(), one.health());
        let ours = self.fighters.iter().filter(|other| other.stands() && other.side == one.side).count();
        let theirs = self.enemies(i).count();
        let do_it = |action| Order { action, target };

        let outnumbered =
            foe.and_then(|foe| foe.flees_outnumbered).is_some_and(|times| theirs as f64 >= ours as f64 * times);
        if health < foe.map_or(0.0, |foe| foe.flees_below).max(posture.flees_below) || outnumbered {
            return Order { action: Action::Flee, target: None };
        }
        for action in [Action::Shoot, Action::LastStand] {
            if allowed.contains(&action) {
                return do_it(action);
            }
        }
        let [every, third] = GUARD_TURN;
        let takes_guard = one.posture == Posture::Defensive && self.turn % every == third;
        if one.breath < posture.guard_below || takes_guard {
            return Order { action: Action::Guard, target: None };
        }
        let enraged = health < foe.map_or(0.0, |foe| foe.enraged_below);
        if allowed.contains(&Action::Heavy) && (enraged || self.dice.roll() < HEAVY_HABIT) {
            return do_it(Action::Heavy);
        }
        do_it(if allowed.contains(&Action::Strike) { Action::Strike } else { Action::Guard })
    }
}

fn foe_of(one: &Fighter) -> Option<&'static Foe> {
    COMBAT.foe(one.foe.as_deref()?)
}
