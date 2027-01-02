use serde::{Deserialize, Serialize};

use super::*;
use crate::ground::draw;

/// Numbers drawn one after the other from a single seed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dice {
    seed: i64,
    pub(super) drawn: i64,
}

impl Dice {
    pub fn new(seed: i64) -> Self {
        Self { seed, drawn: 0 }
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// From 0 to 1.
    pub fn roll(&mut self) -> f64 {
        self.drawn += 1;
        draw(&[self.seed, self.drawn])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub action: Action,
    /// A place among the fighters. Without a valid one, the first enemy still standing.
    pub target: Option<usize>,
}

/// A fight, as it is now. Saved and read again, it goes on as if nothing had happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    pub fighters: Vec<Fighter>,
    pub turn: u32,
    pub log: Vec<Event>,
    pub dice: Dice,
    /// Steps before they touch, from 0 to 2. Only archers act from afar.
    gap: u8,
    /// How many blows each one received in this turn.
    pub(super) struck: Vec<u32>,
    pace: Pace,
    /// The blow that someone may react to.
    coming: Option<Coming>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Pace {
    /// Everyone chose; those who have not acted yet, the quickest first.
    Turns { queue: Vec<(usize, Order)> },
    /// Nobody waits: each one acts every six seconds, at their own time.
    Continuous {
        /// Where each one is in the rhythm, and when they really act, in seconds.
        beat: Vec<f64>,
        due: Vec<f64>,
        /// The one whose turn it is.
        acting: Option<(usize, Action)>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Coming {
    by: usize,
    on: usize,
    action: Action,
    power: f64,
}

/// What a fight needs to go on.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// By turns: everyone chooses, then [`Fight::plan`]. In continuous, a turn went by: it is a
    /// good time to save or to change the pace, and nothing has to be given.
    TurnOver,
    /// In continuous only: this one acts, at this time in seconds. Then [`Fight::order`].
    Act { by: usize, at: f64 },
    /// Someone is struck and may react. Then [`Fight::react`].
    React { by: usize, on: usize, action: Action, choices: Vec<Reaction> },
    /// One side is left, or none.
    Over,
}

impl Fight {
    pub fn new(fighters: Vec<Fighter>, seed: i64, gap: u8) -> Self {
        Self {
            struck: vec![0; fighters.len()],
            fighters,
            turn: 0,
            log: Vec::new(),
            dice: Dice::new(seed),
            gap,
            pace: Pace::Turns { queue: Vec::new() },
            coming: None,
        }
    }

    /// A duel of honour: it stops before anyone is in danger.
    pub fn duel(mut pair: [Fighter; 2], seed: i64) -> Self {
        for (side, one) in pair.iter_mut().enumerate() {
            one.side = side as u8;
            one.floor = (COMBAT.down.duel_stops_at * f64::from(one.max_life)).ceil() as i32;
        }
        Self::new(pair.into(), seed, 0)
    }

    /// The place of the one who strikes first if everyone does the same, chance aside.
    pub fn quickest(&self) -> Option<usize> {
        let quick = |i: &usize| initiative(&self.fighters[*i], Action::Strike, 0.5);
        let standing = (0..self.fighters.len()).filter(|i| self.fighters[*i].stands());
        standing.max_by(|a, b| quick(a).total_cmp(&quick(b)).then(b.cmp(a)))
    }

    pub fn seed(&self) -> i64 {
        self.dice.seed()
    }

    /// Whether only one side is left, or none.
    pub fn is_over(&self) -> bool {
        let mut sides = self.fighters.iter().filter(|one| one.stands()).map(|one| one.side);
        let first = sides.next();
        sides.all(|side| Some(side) == first)
    }

    pub fn is_continuous(&self) -> bool {
        matches!(self.pace, Pace::Continuous { .. })
    }

    /// Whether someone had better choose: more enemies than people, or one worth several.
    pub fn is_dangerous(&self, side: u8) -> bool {
        let standing = |ours: bool| self.fighters.iter().filter(move |one| one.stands() && (one.side == side) == ours);
        standing(false).count() > standing(true).count()
            || standing(false).any(|one| one.foe.as_deref().is_some_and(|slug| DANGEROUS.contains(&slug)))
    }

    /// The blow that waits for a reaction: from whom, and on whom.
    pub fn coming(&self) -> Option<(usize, usize)> {
        self.coming.as_ref().map(|blow| (blow.by, blow.on))
    }

    pub(super) fn enemies(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let side = self.fighters[i].side;
        let enemy = move |one: &Fighter| one.side != side && one.stands();
        (0..self.fighters.len()).filter(move |j| enemy(&self.fighters[*j]))
    }

    /// Goes on until someone has to choose.
    pub fn step(&mut self) -> Step {
        loop {
            if let Some(Coming { by, on, action, .. }) = self.coming {
                return Step::React { by, on, action, choices: self.fighters[on].reactions_to(action) };
            }
            if self.is_over() {
                return Step::Over;
            }
            match &mut self.pace {
                Pace::Turns { queue } if queue.is_empty() => return Step::TurnOver,
                Pace::Turns { queue } => {
                    let (i, order) = queue.remove(0);
                    self.act(i, order);
                }
                Pace::Continuous { due, .. } => {
                    let standing = (0..due.len()).filter(|i| self.fighters[*i].stands());
                    let Some(by) = standing.min_by(|a, b| due[*a].total_cmp(&due[*b])) else { return Step::Over };
                    let at = due[by];
                    let turn = (at / COMBAT.settings.continuous_turn_s).floor() as u32 + 1;
                    if turn == self.turn {
                        return Step::Act { by, at };
                    }
                    let began = self.turn > 0;
                    self.turn = turn;
                    self.struck.fill(0);
                    if began {
                        return Step::TurnOver;
                    }
                }
            }
        }
    }

    /// A turn: the orders are given in advance and in secret, one for each fighter in their order.
    pub fn plan(&mut self, orders: &[Order]) {
        self.turn += 1;
        self.struck.fill(0);
        let mut queue: Vec<(f64, usize, Order)> = Vec::new();
        for (i, (one, order)) in self.fighters.iter().zip(orders).enumerate() {
            if one.stands() {
                queue.push((initiative(one, order.action, self.dice.roll()), i, *order));
            }
        }
        queue.sort_by(|a, b| b.0.total_cmp(&a.0));
        for one in &mut self.fighters {
            one.end(Until::Order);
        }
        self.pace = Pace::Turns { queue: queue.into_iter().map(|(_, i, order)| (i, order)).collect() };
    }

    /// From now on nobody waits. To be called between two turns; the next [`plan`](Self::plan)
    /// brings the turns back.
    pub fn run_on(&mut self) {
        let turn = COMBAT.settings.continuous_turn_s;
        let dice = &mut self.dice;
        let quick: Vec<f64> =
            self.fighters.iter().map(|one| initiative(one, Action::Strike, dice.roll())).collect();
        let first = quick.iter().copied().fold(f64::MIN, f64::max);
        let last = quick.iter().copied().fold(f64::MAX, f64::min);
        let start = f64::from(self.turn) * turn;
        let beat: Vec<f64> =
            quick.iter().map(|one| start + (first - one) / (first - last + 1e-6) * turn * HEAD_START).collect();
        self.pace = Pace::Continuous { due: beat.clone(), beat, acting: None };
    }

    /// In continuous, what the one whose turn it is does.
    pub fn order(&mut self, order: Order) {
        let Step::Act { by, .. } = self.step() else { return };
        if let Pace::Continuous { acting, .. } = &mut self.pace {
            *acting = Some((by, order.action));
        }
        self.act(by, order);
        if self.coming.is_none() {
            self.rest();
        }
    }

    /// Their next turn. A momentum brings it nearer, a lost balance puts it off; nobody acts more
    /// often than another.
    fn rest(&mut self) {
        let Pace::Continuous { beat, due, acting } = &mut self.pace else { return };
        let Some((i, action)) = acting.take() else { return };
        let one = &mut self.fighters[i];
        beat[i] += COMBAT.settings.continuous_turn_s;
        let quick = action.rule().speed + one.states.iter().map(|state| state.rule().initiative).sum::<f64>();
        due[i] = beat[i] + (self.dice.roll() - 0.5) * TREMBLE_S - quick * QUICK_S;
        one.end(Until::Order);
    }

    fn note(&mut self, by: Option<usize>, on: Option<usize>, what: What) {
        self.log.push(Event { turn: self.turn, by, on, what });
    }

    /// Someone does something. All goes through here, whatever the pace.
    fn act(&mut self, i: usize, order: Order) {
        if !self.fighters[i].stands() {
            return self.note(Some(i), None, What::Cancelled);
        }
        let allowed = self.fighters[i].allowed();
        let action = if allowed.contains(&order.action) { order.action } else { Action::Guard };
        let strikes = !matches!(action, Action::Guard | Action::Flee | Action::Yield);
        let asked = order.target.filter(|j| self.enemies(i).any(|enemy| enemy == *j));
        let target = asked.or_else(|| self.enemies(i).next());
        if strikes && target.is_none() {
            return;
        }

        let rule = action.rule();
        let one = &mut self.fighters[i];
        one.end(Until::Action);
        one.cooldowns.retain_mut(|(_, turns)| {
            *turns -= 1;
            *turns > 0
        });
        one.breath = (one.breath + COMBAT.settings.breath.back_per_turn - rule.breath).min(one.max_breath);
        if rule.cooldown > 0 {
            one.cooldowns.push((action, rule.cooldown));
        }
        match (action, target) {
            (Action::Guard, _) => {
                one.get(State::Guarding);
                self.note(Some(i), None, What::Guard);
            }
            (Action::Yield, _) => {
                one.yielded = true;
                self.note(Some(i), None, What::Yield);
            }
            (Action::Flee, _) => self.flee(i),
            (_, Some(j)) => self.strike(i, j, action),
            (_, None) => {}
        }
    }

    fn flee(&mut self, i: usize) {
        let rule = &COMBAT.settings.flee;
        let speed = |one: &Fighter| f64::from(one.stats.dexterity) - one.weight * FLEE_WEIGHT;
        let hunters: Vec<f64> = self.enemies(i).map(|j| speed(&self.fighters[j])).collect();
        let quickest = hunters.iter().copied().reduce(f64::max).unwrap_or(0.0);
        let odds = rule.base
            + rule.per_dexterity * (speed(&self.fighters[i]) - quickest)
            + rule.per_extra_hunter * (hunters.len() as f64 - 1.0)
            + FLEE_GAP * f64::from(self.gap);
        let success = self.dice.roll() < cap(odds, rule.cap);
        let one = &mut self.fighters[i];
        one.fled = success;
        if !success {
            one.get(State::Exposed);
        }
        self.note(Some(i), None, What::Flee { success });
    }

    fn strike(&mut self, i: usize, j: usize, action: Action) {
        let settings = &COMBAT.settings;
        let from_afar = action.rule().ranged;
        if self.gap > 0 && !from_afar {
            self.gap -= 1;
            return self.note(Some(i), None, What::Approach);
        }
        let one = &mut self.fighters[i];
        let mut power = power(one, action, from_afar) * (1.0 + (self.dice.roll() - 0.5) * 2.0 * settings.damage.spread);
        one.wear.weapon += 1;
        if from_afar {
            let rule = &settings.ranged;
            power *= if self.gap > 0 { 1.0 } else { rule.at_contact };
            let odds = rule.base
                + rule.per_dexterity * above(one.stats.dexterity)
                + rule.per_perception * above(one.stats.perception)
                + rule.per_level * one.ranged_level;
            if self.dice.roll() > cap(odds, SHOT_CAP) {
                return self.note(Some(i), Some(j), What::Miss);
            }
        }
        self.coming = Some(Coming { by: i, on: j, action, power });
        if self.fighters[j].reactions_to(action).is_empty() {
            self.react(None);
        }
    }

    /// The chance that a reaction to the coming blow succeeds: the one the screen shows.
    pub fn odds_now(&self, reaction: Reaction) -> Option<f64> {
        let Coming { by, on, action, .. } = self.coming.as_ref()?;
        Some(odds(&self.fighters[*by], &self.fighters[*on], *action, reaction, self.struck[*on]))
    }

    /// The reaction to the coming blow. One they cannot have is none.
    pub fn react(&mut self, reaction: Option<Reaction>) {
        let Some(Coming { by: i, on: j, action, power: blow }) = self.coming.take() else { return };
        let others = self.struck[j];
        self.struck[j] += 1;
        let target = &self.fighters[j];
        let reaction = reaction.filter(|reaction| target.reactions_to(action).contains(reaction));
        let armor = target.armor;
        let mut strike = Strike { action, reaction, success: true, odds: 0.0, lost: 0, returned: 0, life: 0 };
        let chance = reaction.map(|reaction| odds(&self.fighters[i], target, action, reaction, others));
        self.fighters[j].end(Until::Blow);

        match reaction {
            None => strike.lost = self.hurt(j, blow, armor),
            Some(Reaction::Brace) => {
                let rule = Reaction::Brace.rule();
                self.fighters[j].breath -= rule.breath;
                strike.odds = 1.0;
                strike.lost = self.hurt(j, blow * braced(&self.fighters[j]), armor * rule.armor_factor);
            }
            Some(reaction) => {
                let rule = reaction.rule();
                self.fighters[j].breath -= rule.breath;
                strike.odds = chance.unwrap_or(0.0);
                strike.success = self.dice.roll() < strike.odds;
                let end = if strike.success { &rule.success } else { &rule.fail };
                if end.taken > 0.0 {
                    strike.lost = self.hurt(j, blow * end.taken, armor);
                }
                let target = &mut self.fighters[j];
                if reaction == Reaction::Parry && strike.success {
                    let worn = if target.shield { &mut target.wear.shield } else { &mut target.wear.weapon };
                    *worn += 1;
                }
                // A feint is only worth something against someone who moves.
                if action.rule().opens.contains(&reaction) {
                    target.get(State::Exposed);
                } else if let Some(state) = end.gives.filter(|_| !target.is_down()) {
                    target.get(state);
                }
                let stands = !target.is_down();
                if let Some(state) = end.foe_gets {
                    self.fighters[i].get(state);
                }
                if end.returns > 0.0 && stands {
                    let back = power(&self.fighters[j], Action::Strike, false) * end.returns;
                    let back = back * (RETURNED[0] + RETURNED[1] * self.dice.roll());
                    strike.returned = self.hurt(i, back, self.fighters[i].armor);
                }
            }
        }
        strike.life = self.fighters[j].life;
        self.note(Some(i), Some(j), What::Strike(strike));
        for (by, on) in [(i, j), (j, i)] {
            if self.fighters[on].is_down() {
                self.note(Some(by), Some(on), What::Down);
            }
        }
        self.rest();
    }

    /// An armour may stop a whole blow, but not always: no fight is without risk.
    fn hurt(&mut self, i: usize, blow: f64, armor: f64) -> i32 {
        let rule = &COMBAT.settings.damage;
        let mut lost = through(blow, armor).round_ties_even() as i32;
        if lost == 0 && self.dice.roll() < rule.gap_chance {
            lost = rule.gap_damage;
        }
        let one = &mut self.fighters[i];
        one.life -= lost;
        if one.floor > 0 {
            one.life = one.life.max(one.floor);
        }
        one.wear.armor += u32::from(one.armor > 0.0);
        lost
    }
}
