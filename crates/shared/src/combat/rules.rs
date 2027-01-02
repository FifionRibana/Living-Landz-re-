//! What a blow is worth, and the chance to escape it: the same functions for the fight, for what
//! the screen shows, and for the habits.

use super::*;

pub(super) fn cap(x: f64, [least, most]: [f64; 2]) -> f64 {
    x.min(most).max(least)
}

/// A blow before the armour and the reaction, and before chance.
pub fn power(one: &Fighter, action: Action, from_afar: bool) -> f64 {
    let rule = &COMBAT.settings.damage;
    let (vigor, dexterity) = (above(one.stats.vigor), above(one.stats.dexterity));
    let (body, level) = if from_afar {
        (rule.per_dexterity_ranged * dexterity, one.ranged_level)
    } else {
        (rule.per_vigor * vigor + rule.per_dexterity * dexterity, one.level)
    };
    one.damage * (1.0 + body) * (1.0 + rule.per_level * level) * action.rule().damage
}

/// Who acts first. A wound slows down, but never by more than three points. `tremble`: from 0 to 1.
pub fn initiative(one: &Fighter, action: Action, tremble: f64) -> f64 {
    let rule = &COMBAT.settings.initiative;
    f64::from(one.stats.dexterity) * rule.dexterity
        + one.level * rule.skill
        + one.weight * rule.weight
        + rule.wound_max * (1.0 - f64::from(one.life.max(0)) / f64::from(one.max_life))
        + one.states.iter().map(|state| state.rule().initiative).sum::<f64>()
        + action.rule().speed
        + (tremble - 0.5) * 2.0 * rule.spread
}

/// The chance that a reaction succeeds. `others`: how many struck the same person in this turn.
pub fn odds(attacker: &Fighter, target: &Fighter, action: Action, reaction: Reaction, others: u32) -> f64 {
    if reaction == Reaction::Brace {
        return 1.0;
    }
    let settings = &COMBAT.settings;
    let (rule, action) = (reaction.rule(), action.rule());
    let mut odds = rule.base
        + rule.own.of(&target.stats)
        + rule.foe.of(&attacker.stats)
        + rule.per_level * (target.level - attacker.level);
    let shield = if target.shield { rule.shield } else { 0.0 };
    let bare = if target.bare_hands { rule.bare } else { 0.0 };
    odds += rule.per_weight * target.weight + shield + bare;
    let around = &settings.surrounded;
    odds += action.react
        + action.react_by.get(&reaction).unwrap_or(&0.0)
        + (around.per_extra_attacker * f64::from(others)).max(around.max)
        + target.states.iter().map(|state| state.rule().reaction).sum::<f64>();
    if f64::from(target.life) < settings.last_breath.below * f64::from(target.max_life) {
        odds += settings.last_breath.reaction;
    }
    cap(odds, settings.reaction_cap)
}

/// The part of a blow that someone who braces takes.
pub(super) fn braced(one: &Fighter) -> f64 {
    let rule = Reaction::Brace.rule();
    cap(rule.taken + rule.own.of(&one.stats), rule.range)
}

pub(super) fn through(blow: f64, armor: f64) -> f64 {
    (blow - armor).max(0.0)
}

/// What a reaction costs on average, in life.
pub fn expected(blow: f64, odds: f64, target: &Fighter, reaction: Reaction) -> f64 {
    let rule = reaction.rule();
    if reaction == Reaction::Brace {
        return through(blow * braced(target), target.armor * rule.armor_factor);
    }
    let given_back = if reaction == Reaction::Counter { odds * COUNTER_HOPE * target.damage } else { 0.0 };
    odds * through(blow * rule.success.taken, target.armor)
        + (1.0 - odds) * through(blow * rule.fail.taken, target.armor)
        - given_back
}
