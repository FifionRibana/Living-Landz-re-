use serde::{Deserialize, Serialize};

use super::*;
use crate::people::Stats;

/// What a person brings to a fight.
#[derive(Debug, Clone)]
pub struct Person<'a> {
    pub side: u8,
    pub stats: Stats,
    /// In close combat, then from afar.
    pub level: f64,
    pub ranged_level: f64,
    pub weapon: &'a Weapon,
    /// Of the weapon, from 0 to 100.
    pub quality: f64,
    pub armor: &'a Armor,
    pub shield: bool,
    pub posture: Posture,
    /// The best one for them if nobody chose.
    pub habit: Option<Reaction>,
}

/// Someone in a fight, a person or a beast, as they are now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fighter {
    pub side: u8,
    /// The beast or the bandit it is, by slug.
    pub foe: Option<String>,
    pub stats: Stats,
    pub level: f64,
    pub ranged_level: f64,
    /// Under zero, they were beaten harder than needed.
    pub life: i32,
    pub max_life: i32,
    /// Life never goes lower, and who comes down to it is beaten: nothing but in a duel.
    #[serde(default)]
    pub floor: i32,
    pub breath: i32,
    pub max_breath: i32,
    pub damage: f64,
    pub armor: f64,
    pub weight: f64,
    pub shield: bool,
    pub bare_hands: bool,
    pub ranged: bool,
    /// What they know how to do.
    pub actions: Vec<Action>,
    pub reactions: Vec<Reaction>,
    pub posture: Posture,
    /// The companion that someone protective watches over, by their place.
    #[serde(default)]
    pub protects: Option<usize>,
    pub habit: Reaction,
    pub states: Vec<State>,
    /// Turns before doing it again.
    pub cooldowns: Vec<(Action, u32)>,
    pub wear: Wear,
    pub fled: bool,
    pub yielded: bool,
}

/// What their things went through: blows given, blows stopped by the shield, blows received.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wear {
    pub weapon: u32,
    pub shield: u32,
    pub armor: u32,
}

impl Fighter {
    pub fn person(person: &Person) -> Self {
        let &Person { stats, weapon, armor, shield, .. } = person;
        let Combat { settings, shield: shield_rule, .. } = &*COMBAT;
        let life = settings.health.base + settings.health.per_vigor * stats.vigor;
        let mut one = Self {
            side: person.side,
            foe: None,
            stats,
            level: person.level,
            ranged_level: person.ranged_level,
            life,
            max_life: life,
            floor: 0,
            breath: 0,
            max_breath: 0,
            damage: weapon.damage * settings.quality.effect(person.quality),
            armor: armor.armor,
            weight: weapon.weight + armor.weight + if shield { shield_rule.weight } else { 0.0 },
            shield,
            bare_hands: weapon.slug == "fists",
            ranged: weapon.ranged,
            actions: if weapon.ranged {
                vec![Action::Shoot, Action::Strike, Action::Guard, Action::Flee]
            } else {
                vec![
                    Action::Strike,
                    Action::Heavy,
                    Action::Feint,
                    Action::Guard,
                    Action::LastStand,
                    Action::Flee,
                ]
            },
            reactions: vec![Reaction::Dodge, Reaction::Parry, Reaction::Brace, Reaction::Counter],
            posture: person.posture,
            protects: None,
            habit: Reaction::Brace,
            states: Vec::new(),
            cooldowns: Vec::new(),
            wear: Wear::default(),
            fled: false,
            yielded: false,
        };
        one.catch_breath();
        one.habit = person.habit.unwrap_or_else(|| one.natural_habit());
        one
    }

    /// A beast, or a bandit with a weapon of this quality.
    pub fn foe(foe: &Foe, side: u8, quality: f64) -> Self {
        let [vigor, dexterity, perception, mind, will, presence] = foe.stats;
        let stats = Stats { vigor, dexterity, perception, mind, will, presence };
        let bare = COMBAT.weapon("fists").unwrap();
        let (weapon, armor) = match &foe.body {
            Body::Armed { weapon, armor_worn } => (COMBAT.weapon(weapon), COMBAT.armor(armor_worn)),
            Body::Beast { .. } => (None, None),
        };
        let mut one = Self::person(&Person {
            side,
            stats,
            level: foe.level,
            ranged_level: foe.level,
            weapon: weapon.unwrap_or(bare),
            quality,
            armor: armor.unwrap_or_else(|| COMBAT.armor("none").unwrap()),
            shield: false,
            posture: Posture::Aggressive,
            habit: Some(foe.reactions[0]),
        });
        if let Body::Beast { health, damage, armor, weight } = foe.body {
            (one.life, one.max_life) = (health, health);
            (one.damage, one.armor, one.weight) = (damage, armor, weight);
        }
        one.foe = Some(foe.slug.clone());
        one.actions = [&foe.actions[..], &[Action::Guard, Action::Flee]].concat();
        one.reactions = foe.reactions.clone();
        one
    }

    fn catch_breath(&mut self) {
        let breath = &COMBAT.settings.breath;
        self.max_breath = breath.base + breath.per_vigor * self.stats.vigor;
        self.breath = self.max_breath;
    }

    pub fn stands(&self) -> bool {
        !self.is_down() && !self.fled && !self.yielded
    }

    pub fn is_down(&self) -> bool {
        self.life <= self.floor
    }

    /// The part of the life that is left.
    pub fn health(&self) -> f64 {
        f64::from(self.life) / f64::from(self.max_life)
    }

    pub(super) fn is(&self, state: State) -> bool {
        self.states.contains(&state)
    }

    pub(super) fn get(&mut self, state: State) {
        if !self.is(state) {
            self.states.push(state);
        }
    }

    pub(super) fn end(&mut self, until: Until) {
        self.states.retain(|state| state.rule().until != until);
    }

    /// What they can do now: what they know, when they have rested from it and have the breath.
    pub fn allowed(&self) -> Vec<Action> {
        let can = |action: &Action| {
            let rule = action.rule();
            !self.cooldowns.iter().any(|(tired, _)| tired == action)
                && self.breath >= rule.breath
                && rule.below.is_none_or(|below| f64::from(self.life) <= below * f64::from(self.max_life))
        };
        self.actions.iter().copied().filter(can).chain([Action::Yield]).collect()
    }

    /// How they can react to an action.
    pub fn reactions_to(&self, action: Action) -> Vec<Reaction> {
        let can = |reaction: &Reaction| {
            let rule = reaction.rule();
            let stops_arrows = match reaction {
                Reaction::Dodge | Reaction::Brace => true,
                Reaction::Parry => self.shield,
                Reaction::Counter => false,
            };
            self.breath >= rule.breath
                && (stops_arrows || !action.rule().ranged)
                && rule
                    .needs
                    .as_ref()
                    .is_none_or(|needs| self.stats.dexterity >= needs.dexterity && self.level >= needs.level)
        };
        self.reactions.iter().copied().filter(can).collect()
    }
}
