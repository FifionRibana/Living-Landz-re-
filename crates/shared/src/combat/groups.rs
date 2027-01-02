//! The battles: groups on the cells of the map. A group fights as a person who would be the mean of
//! its members, times those who are in contact. Blows, reactions and chance are those of a [`Fight`].

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::rules::{braced, through};
use super::*;
use crate::grid::GridCell;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub side: u8,
    pub kind: GroupKind,
    /// The mean of its members.
    pub body: Fighter,
    /// Those who still fight, and those who began.
    pub count: u32,
    pub first: u32,
    /// Of all of them together.
    pub life: f64,
    /// Where they are, the officer first.
    pub cells: Vec<GridCell>,
    /// Nothing once the officer fell, or without one.
    pub officer: Option<Officer>,
    /// A lord fights beside them.
    pub lord: bool,
    pub wall: usize,
    pub morale: f64,
    pub order: GroupOrder,
    pub routs: bool,
    /// Too far to come back.
    pub gone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Officer {
    pub presence: f64,
    pub command: f64,
}

impl Group {
    pub fn new(side: u8, kind: GroupKind, body: Fighter, count: u32, at: GridCell, officer: Option<Officer>) -> Self {
        let rule = &COMBAT.groups.morale;
        let presence = officer.map_or(0.0, |officer| officer.presence);
        let morale = rule.base + rule.per_presence * presence + rule.per_level * body.level;
        Self {
            side,
            kind,
            count,
            first: count,
            life: f64::from(count) * f64::from(body.max_life),
            cells: vec![at],
            officer,
            lord: false,
            wall: 0,
            morale: morale.min(rule.max),
            order: GroupOrder::Hold,
            routs: false,
            gone: false,
            body,
        }
    }

    pub fn is_active(&self) -> bool {
        self.count > 0 && !self.gone
    }

    pub fn holds(&self) -> bool {
        self.is_active() && !self.routs
    }

    /// Where its officer is.
    pub fn heart(&self) -> GridCell {
        self.cells[0]
    }

    /// The fewest steps between two groups: to touch one of its cells is enough to fight.
    fn distance(&self, other: &Self) -> i32 {
        self.cells.iter().map(|cell| other.from(*cell)).min().unwrap_or(0)
    }

    fn from(&self, cell: GridCell) -> i32 {
        self.cells.iter().map(|ours| steps(*ours, cell)).min().unwrap_or(0)
    }

    /// The lord comes beside them, or leaves them.
    pub fn joined(&mut self, lord: bool) {
        if self.lord != lord {
            let rule = &COMBAT.groups;
            self.morale += if lord { rule.commander.morale } else { -rule.commander.morale };
            self.morale = self.morale.min(rule.morale.max);
            self.lord = lord;
        }
    }

    /// Where it is in the order of a turn. `tremble`: from 0 to 1.
    fn initiative(&self, tremble: f64) -> f64 {
        let (rule, groups) = (&COMBAT.settings.initiative, &COMBAT.groups);
        let officer = self.officer.map_or(groups.officer.initiative_if_lost, |officer| {
            (officer.command + officer.presence) * rule.group_officer
        });
        f64::from(self.body.stats.dexterity) * GROUP_AGILITY
            + officer
            + self.body.weight * rule.weight * GROUP_AGILITY
            + self.order.rule().speed
            + if self.lord { groups.commander.initiative } else { 0.0 }
            + rule.wound_max * (1.0 - f64::from(self.count) / f64::from(self.first))
            + (tremble - 0.5) * 2.0 * rule.spread
            + GROUP_INITIATIVE
    }

    /// Without enough people, a wall is worth almost nothing.
    fn behind_wall(&self) -> f64 {
        let walls = &COMBAT.walls;
        1.0 + (walls.levels[self.wall] - 1.0) * (f64::from(self.count) / walls.men_per_cell).min(1.0)
    }

    /// What they can do against a blow.
    fn reactions_to(&self, order: GroupOrder) -> Vec<Reaction> {
        self.body.reactions_to(action_of(order))
    }
}

/// A blow of a group is worth the one of a person.
fn action_of(order: GroupOrder) -> Action {
    if order == GroupOrder::Shoot { Action::Shoot } else { Action::Strike }
}

fn steps(a: GridCell, b: GridCell) -> i32 {
    a.to_hex().unsigned_distance_to(b.to_hex()) as i32
}

/// In the order of the reference: between two cells that are worth the same, the first is taken.
const AROUND: [(i32, i32); 6] = [(0, 1), (0, -1), (1, 0), (1, -1), (-1, 1), (-1, 0)];

fn around(cell: GridCell) -> impl Iterator<Item = GridCell> {
    AROUND.iter().map(move |(q, r)| GridCell { q: cell.q + q, r: cell.r + r })
}

/// How many battles are played ahead to tell a risk.
const TRIALS: i64 = 100;

/// What a group is told to do, and against which one.
pub type Command = (GroupOrder, Option<usize>);

/// A battle, as it is now. Saved and read again, it goes on as if nothing had happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Battle {
    pub groups: Vec<Group>,
    /// The cover of each cell, by slug. Those that are missing are meadow.
    #[serde(with = "pairs")]
    pub ground: HashMap<GridCell, String>,
    pub turn: u32,
    pub log: Vec<GroupEvent>,
    dice: Dice,
    /// On how many cells a big group spreads. One is the reference.
    cells_max: usize,
    /// How many groups struck each one in this turn.
    struck: Vec<u32>,
    commands: Vec<Command>,
    /// Those who have not acted yet, the quickest first.
    queue: Vec<usize>,
    /// Those whom nobody saw in the woods.
    hidden: Vec<usize>,
    coming: Option<GroupBlow>,
    /// The last turn is not closed.
    playing: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct GroupBlow {
    by: usize,
    on: usize,
    order: GroupOrder,
    part: f64,
    /// A friend holds the same enemy.
    helped: bool,
}

/// A line of the log: which groups, and what.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupEvent {
    pub turn: u32,
    pub by: Option<usize>,
    pub on: Option<usize>,
    pub what: GroupWhat,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GroupWhat {
    Hit { order: GroupOrder, reaction: Reaction, success: bool, lost: u32 },
    Return { lost: u32 },
    Ambush { lost: u32 },
    Move { order: GroupOrder },
    Officer,
    Commander,
    Rout,
    Rally,
}

impl GroupWhat {
    /// The name of its sentences in `combat.json`.
    pub fn key(&self) -> String {
        match self {
            Self::Hit { reaction: Reaction::Brace, .. } => "group.hit".into(),
            Self::Hit { reaction, success, .. } => {
                format!("group.{}.{}", reaction.slug(), if *success { "success" } else { "fail" })
            }
            Self::Return { .. } => "group.return".into(),
            Self::Ambush { .. } => "group.ambush".into(),
            Self::Move { .. } => "group.move".into(),
            Self::Officer => "group.officer".into(),
            Self::Commander => "group.commander".into(),
            Self::Rout => "group.rout".into(),
            Self::Rally => "group.rally".into(),
        }
    }

    pub fn sentence(&self) -> Option<&'static str> {
        COMBAT.log.get(&self.key())?.first().map(String::as_str)
    }

    /// People lost by the group that the line is about.
    pub fn lost(&self) -> Option<u32> {
        match *self {
            Self::Hit { lost, .. } | Self::Return { lost } | Self::Ambush { lost } => Some(lost),
            _ => None,
        }
    }
}

/// What a battle needs to go on.
#[derive(Debug, Clone, PartialEq)]
pub enum BattleStep {
    /// Everyone chooses, then [`Battle::plan`].
    TurnOver,
    /// A group is struck and may react. Then [`Battle::react`].
    React { by: usize, on: usize, order: GroupOrder, choices: Vec<Reaction> },
    /// One side is left, or none, or the last turn is over: each keeps what it holds.
    Over,
}

impl Battle {
    /// A big group spreads on several cells.
    pub fn new(groups: Vec<Group>, ground: HashMap<GridCell, String>, seed: i64) -> Self {
        let mut battle = Self::on_one_cell(groups, ground, seed);
        battle.cells_max = COMBAT.groups.spread.cells_max;
        for i in 0..battle.groups.len() {
            battle.form(i);
        }
        battle
    }

    /// As in the reference: a group holds on one cell, whatever its size.
    pub fn on_one_cell(groups: Vec<Group>, ground: HashMap<GridCell, String>, seed: i64) -> Self {
        Self {
            struck: vec![0; groups.len()],
            commands: vec![(GroupOrder::Hold, None); groups.len()],
            groups,
            ground,
            turn: 0,
            log: Vec::new(),
            dice: Dice::new(seed),
            cells_max: 1,
            queue: Vec::new(),
            hidden: Vec::new(),
            coming: None,
            playing: false,
        }
    }

    pub fn dice(&self) -> &Dice {
        &self.dice
    }

    pub fn cover(&self, cell: GridCell) -> &'static Cover {
        let slug = self.ground.get(&cell).map_or("plain", String::as_str);
        COMBAT.cover(slug).unwrap_or_else(|| COMBAT.cover("plain").unwrap())
    }

    /// The side still has a group that fights.
    pub fn holds(&self, side: u8) -> bool {
        self.groups.iter().any(|group| group.side == side && group.holds())
    }

    pub fn is_over(&self) -> bool {
        !self.playing && (!self.holds(0) || !self.holds(1) || self.turn >= COMBAT.groups.max_turns)
    }

    /// The enemies of a group that are still there.
    fn enemies(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let side = self.groups[i].side;
        (0..self.groups.len()).filter(move |j| self.groups[*j].side != side && self.groups[*j].is_active())
    }

    fn nearest(&self, i: usize, among: impl Iterator<Item = usize>) -> Option<usize> {
        among.min_by_key(|j| self.groups[*j].from(self.groups[i].heart()))
    }

    /// All of it is in the woods, and no enemy touches it.
    pub fn is_hidden(&self, i: usize) -> bool {
        let group = &self.groups[i];
        group.is_active()
            && group.cells.iter().all(|cell| self.cover(*cell).hides)
            && !self.enemies(i).any(|j| self.groups[j].distance(group) <= 1)
    }

    /// Who would act first with these orders, chance aside: a forecast, not a promise.
    pub fn likely_order(&self, orders: &[GroupOrder]) -> Vec<(usize, f64)> {
        let quick = |(i, group): (usize, &Group)| {
            let order = if group.routs { GroupOrder::Withdraw } else { orders[i] };
            (i, Group { order, ..group.clone() }.initiative(0.5))
        };
        let active = self.groups.iter().enumerate().filter(|(_, group)| group.is_active());
        let mut order: Vec<(usize, f64)> = active.map(quick).collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        order
    }

    /// What the groups of a side do without orders: plain on purpose, so that it is worth to be here.
    pub fn habit(&self, i: usize, posture: Posture) -> Command {
        let group = &self.groups[i];
        let Some(target) = self.nearest(i, self.enemies(i).filter(|j| !self.groups[*j].routs)) else {
            return (GroupOrder::Hold, None);
        };
        let reach = group.kind.rule().reach;
        let far = group.distance(&self.groups[target]);
        let few = f64::from(group.count) < f64::from(group.first) * CAUTIOUS_BELOW;
        let order = match posture {
            _ if reach > 1 && far <= self.reach(i) => GroupOrder::Shoot,
            Posture::Defensive => GroupOrder::Hold,
            Posture::Cautious if few => GroupOrder::Withdraw,
            _ => GroupOrder::Charge,
        };
        (order, Some(target))
    }

    fn reach(&self, i: usize) -> i32 {
        let group = &self.groups[i];
        (group.kind.rule().reach + self.cover(group.heart()).reach) as i32
    }

    /// What a group can do: only archers shoot, and a group in rout does nothing.
    pub fn allowed(&self, i: usize) -> Vec<GroupOrder> {
        let group = &self.groups[i];
        let can = |order: &GroupOrder| *order != GroupOrder::Shoot || group.kind.rule().reach > 1;
        if group.holds() { GroupOrder::ALL.into_iter().filter(can).collect() } else { Vec::new() }
    }

    /// The chance that a lord beside this group is wounded before the end: these orders now, then
    /// everyone by habit. Played ahead with other chances, so that it says nothing of what will be.
    pub fn risk(&self, i: usize, commands: &[Command], postures: &[Posture]) -> f64 {
        let wounded = |seed: &i64| {
            let mut ahead = Self { log: Vec::new(), dice: Dice::new(*seed), ..self.clone() };
            for (z, group) in ahead.groups.iter_mut().enumerate() {
                if group.side == self.groups[i].side {
                    group.joined(z == i);
                }
            }
            ahead.plan(commands);
            loop {
                match ahead.step() {
                    BattleStep::Over => return !ahead.groups[i].lord,
                    BattleStep::React { .. } => ahead.react(ahead.usual().unwrap_or(Reaction::Brace)),
                    BattleStep::TurnOver => {
                        let commands: Vec<Command> = (0..postures.len()).map(|z| ahead.habit(z, postures[z])).collect();
                        ahead.plan(&commands);
                    }
                }
                if !ahead.groups[i].lord {
                    return true;
                }
            }
        };
        (1..=TRIALS).filter(wounded).count() as f64 / TRIALS as f64
    }

    /// The reaction that is the safest for the people of a group, if nobody chooses.
    pub fn usual(&self) -> Option<Reaction> {
        let GroupBlow { by, on, order, .. } = self.coming.as_ref()?;
        let (one, target) = (&self.groups[*by].body, &self.groups[*on]);
        let action = action_of(*order);
        let blow = power(one, action, false);
        let cost = |reaction: &Reaction| {
            expected(blow, odds(one, &target.body, action, *reaction, 0), &target.body, *reaction)
        };
        let known = target.reactions_to(*order).into_iter().filter(|reaction| *reaction != Reaction::Counter);
        known.min_by(|a, b| cost(a).total_cmp(&cost(b)))
    }

    /// The chance that a reaction to the coming blow succeeds: the one the screen shows.
    pub fn odds_now(&self, reaction: Reaction) -> Option<f64> {
        let GroupBlow { by, on, order, .. } = self.coming.as_ref()?;
        let others = self.struck[*on].saturating_sub(1);
        Some(odds(&self.groups[*by].body, &self.groups[*on].body, action_of(*order), reaction, others))
    }

    /// The blow that waits for a reaction: from whom, and on whom.
    pub fn coming(&self) -> Option<(usize, usize)> {
        self.coming.as_ref().map(|blow| (blow.by, blow.on))
    }

    /// A turn: the orders are given in advance and in secret, one for each group.
    pub fn plan(&mut self, commands: &[Command]) {
        self.turn += 1;
        self.playing = true;
        self.struck.fill(0);
        self.commands = commands.to_vec();
        for (group, (order, _)) in self.groups.iter_mut().zip(commands) {
            group.order = if group.routs { GroupOrder::Withdraw } else { *order };
        }
        let waits = |i: &usize| self.groups[*i].order == GroupOrder::Hold && self.is_hidden(*i);
        self.hidden = (0..self.groups.len()).filter(waits).collect();
        let mut queue = Vec::new();
        for (i, group) in self.groups.iter().enumerate().filter(|(_, group)| group.is_active()) {
            queue.push((i, group.initiative(self.dice.roll())));
        }
        queue.sort_by(|a, b| b.1.total_cmp(&a.1));
        self.queue = queue.into_iter().map(|(i, _)| i).collect();
    }

    /// Goes on until someone has to choose.
    pub fn step(&mut self) -> BattleStep {
        loop {
            if let Some(GroupBlow { by, on, order, .. }) = self.coming {
                return BattleStep::React { by, on, order, choices: self.groups[on].reactions_to(order) };
            }
            if !self.queue.is_empty() {
                let i = self.queue.remove(0);
                if self.groups[i].is_active() {
                    self.act(i);
                }
            } else if self.playing {
                self.close_turn();
            } else {
                return if self.is_over() { BattleStep::Over } else { BattleStep::TurnOver };
            }
        }
    }

    fn act(&mut self, i: usize) {
        if self.groups[i].routs {
            return self.run_away(i);
        }
        let (order, asked) = self.commands[i];
        let target = match asked {
            Some(j) if !self.groups[j].is_active() => self.nearest(i, self.enemies(i)),
            asked => asked,
        };
        self.obey(i, order, target);
        if self.coming.is_none() {
            self.spring(i);
        }
    }

    fn run_away(&mut self, i: usize) {
        if let Some(enemy) = self.nearest(i, self.enemies(i)) {
            let from = self.closest_cell(i, enemy);
            self.march(i, from, true);
        }
        let heart = self.groups[i].heart();
        let gone = self.enemies(i).all(|j| self.groups[j].from(heart) > GONE_BEYOND);
        self.groups[i].gone = gone;
    }

    fn obey(&mut self, i: usize, order: GroupOrder, target: Option<usize>) {
        let rule = order.rule();
        if order == GroupOrder::Withdraw {
            self.groups[i].morale += rule.morale;
            let from = target.map_or(self.groups[i].heart(), |j| self.closest_cell(i, j));
            self.march(i, from, true);
            return self.note(Some(i), None, GroupWhat::Move { order });
        }
        let Some(j) = target.filter(|_| order != GroupOrder::Hold) else { return };
        let far = self.groups[i].distance(&self.groups[j]);
        if order == GroupOrder::Shoot {
            if self.groups[i].kind.rule().reach > 1 && (1..=self.reach(i)).contains(&far) {
                let part = rule.damage * if far <= 1 { GROUP_SHOT_AT_CONTACT } else { 1.0 };
                self.coming = Some(GroupBlow { by: i, on: j, order, part, helped: false });
            }
            return;
        }
        if far > 1 {
            let to = self.closest_cell(i, j);
            self.march(i, to, false);
        }
        if self.groups[i].distance(&self.groups[j]) > 1 {
            return self.note(Some(i), None, GroupWhat::Move { order });
        }
        let side = self.groups[i].side;
        let helped = self.groups.iter().enumerate().any(|(z, group)| {
            z != i && group.side == side && group.holds() && group.distance(&self.groups[j]) <= 1
        });
        let mut part = rule.with_ally.filter(|_| helped).unwrap_or(rule.damage);
        if order == GroupOrder::Charge && far <= 1 {
            part *= CHARGE_AT_CONTACT;
        }
        self.struck[j] += 1;
        if self.struck[j] == 2 {
            self.groups[j].morale += COMBAT.groups.morale.surrounded;
        }
        self.coming = Some(GroupBlow { by: i, on: j, order, part, helped });
    }

    /// The reaction to the coming blow. One they cannot have is the usual one.
    pub fn react(&mut self, reaction: Reaction) {
        let usual = self.usual();
        let Some(GroupBlow { by: i, on: j, order, part, helped }) = self.coming.take() else { return };
        let able = self.groups[j].reactions_to(order).contains(&reaction);
        let reaction = if able { reaction } else { usual.unwrap_or(Reaction::Brace) };
        let (blow, success) = self.blow(i, j, part, order, reaction);
        let lost = self.lose(j, blow, i);
        self.note(Some(i), Some(j), GroupWhat::Hit { order, reaction, success, lost });
        let target = &self.groups[j];
        if order != GroupOrder::Shoot && target.count > 0 && !target.routs {
            let [won, missed] = RETURN_BY_COUNTER;
            let back = target.order.rule().returns.unwrap_or(COMBAT.groups.return_blow)
                * if order == GroupOrder::Flank && helped { RETURN_WHEN_FLANKED } else { 1.0 }
                * match reaction {
                    Reaction::Counter => if success { won } else { missed },
                    _ => 1.0,
                };
            let (blow, _) = self.blow(j, i, back, GroupOrder::Hold, Reaction::Brace);
            let lost = self.lose(i, blow, j);
            self.note(Some(i), Some(j), GroupWhat::Return { lost });
        }
        self.spring(i);
    }

    /// Those who waited in the woods come out on a group that passes by.
    fn spring(&mut self, i: usize) {
        for z in 0..self.groups.len() {
            let (one, other) = (&self.groups[z], &self.groups[i]);
            if !self.hidden.contains(&z)
                || one.side == other.side
                || !one.is_active()
                || !other.is_active()
                || one.distance(other) > 1
            {
                continue;
            }
            self.hidden.retain(|hidden| *hidden != z);
            let part = self.cover(one.heart()).ambush * AMBUSH_DAMAGE;
            let (blow, _) = self.blow(z, i, part, GroupOrder::Charge, Reaction::Brace);
            let lost = self.lose(i, blow, z);
            self.note(Some(z), Some(i), GroupWhat::Ambush { lost });
        }
    }

    /// What a blow takes from a group, in life, and whether its reaction succeeded.
    fn blow(&mut self, i: usize, j: usize, part: f64, order: GroupOrder, reaction: Reaction) -> (f64, bool) {
        let rules = &COMBAT.groups;
        let (one, target) = (&self.groups[i], &self.groups[j]);
        let action = action_of(order);
        let shot = order == GroupOrder::Shoot;
        let lord = if one.lord { rules.commander.damage } else { 1.0 };
        // The order sets the strength of the blow, not the action.
        let power = power(&one.body, Action::Strike, shot) * lord;
        let (each, success) = if reaction == Reaction::Brace {
            let armor = target.body.armor * Reaction::Brace.rule().armor_factor;
            (through(power * braced(&target.body), armor), true)
        } else {
            let others = self.struck[j].saturating_sub(1);
            let success = self.dice.roll() < odds(&one.body, &target.body, action, reaction, others);
            let rule = reaction.rule();
            let taken = if success { rule.success.taken } else { rule.fail.taken };
            (through(power * taken, target.body.armor), success)
        };
        let each = if reaction == Reaction::Dodge && success { 0.0 } else { each.max(1.0) };
        let covers = target.cells.iter().map(|cell| self.cover(*cell).cover).sum::<f64>();
        let cover = if target.order.rule().breaks_cover { 0.0 } else { covers / target.cells.len() as f64 };
        let cover = cover * if shot { 1.0 } else { COVER_AT_CONTACT };
        let mut life = each * f64::from(one.count.min(rules.front)) * part * rules.pace * one.kind.rule().damage
            * target.order.rule().taken
            * (1.0 - cover)
            / target.behind_wall()
            * versus(one, target, order)
            * (RETURNED[0] + RETURNED[1] * self.dice.roll());
        if let Some(near) = self.near(&self.groups[i], |cover| cover.damage_near).reduce(f64::max) {
            life *= near;
        }
        (life, success)
    }

    /// What the covers around a group give it.
    fn near(&self, group: &Group, what: fn(&Cover) -> Option<(i32, f64)>) -> impl Iterator<Item = f64> {
        let here = move |(cell, slug): (&GridCell, &String)| {
            let (reach, worth) = what(COMBAT.cover(slug)?)?;
            (group.from(*cell) <= reach).then_some(worth)
        };
        self.ground.iter().filter_map(here)
    }

    /// Gives the people lost.
    fn lose(&mut self, j: usize, blow: f64, by: usize) -> u32 {
        let rules = &COMBAT.groups;
        let group = &mut self.groups[j];
        let (before, each) = (group.count, f64::from(group.body.max_life));
        group.life = (group.life - blow).max(0.0);
        group.count = before.min((group.life / each).ceil() as u32);
        let lost = before - group.count;
        let part = blow.min(f64::from(before) * each) / (f64::from(group.first) * each);
        group.morale += rules.morale.lost_share * part;
        let factor = rules.officer.lost_factor.get(&group.order).unwrap_or(&1.0);
        if group.officer.is_some() && self.dice.roll() < part * rules.officer.lost_per_share * factor {
            group.officer = None;
            group.morale += rules.morale.officer_lost;
            self.note(Some(by), Some(j), GroupWhat::Officer);
        }
        let group = &mut self.groups[j];
        if group.lord && self.dice.roll() < part * rules.commander.wounded_per_share {
            group.lord = false;
            let side = group.side;
            self.note(Some(by), Some(j), GroupWhat::Commander);
            for group in self.groups.iter_mut().filter(|group| group.side == side) {
                group.morale += rules.morale.commander_lost;
            }
        }
        lost
    }

    fn close_turn(&mut self) {
        let rule = &COMBAT.groups.morale;
        for i in 0..self.groups.len() {
            if !self.groups[i].is_active() {
                continue;
            }
            let heart = self.near(&self.groups[i], |cover| cover.morale_near).fold(0.0, f64::max);
            let group = &mut self.groups[i];
            let back = if group.officer.is_some() { rule.back_per_turn } else { 0.0 };
            group.morale = (group.morale + back + heart).min(rule.max);
            let side = group.side;
            if !group.routs && group.morale < rule.rout_below {
                group.routs = true;
                self.note(None, Some(i), GroupWhat::Rout);
                for (z, other) in self.groups.iter_mut().enumerate() {
                    if z != i && other.side == side {
                        other.morale += rule.ally_routs;
                    }
                }
            } else if group.routs && group.morale >= rule.rally_from {
                group.routs = false;
                self.note(Some(i), None, GroupWhat::Rally);
            }
        }
        for group in &mut self.groups {
            group.cells.truncate(wanted(group.count, self.cells_max));
        }
        self.playing = false;
    }

    // ---------- Ground ----------

    /// The cell of a group that is the nearest to the officer of another.
    fn closest_cell(&self, i: usize, j: usize) -> GridCell {
        let heart = self.groups[i].heart();
        self.groups[j].cells.iter().copied().min_by_key(|cell| steps(heart, *cell)).unwrap_or(heart)
    }

    /// Whether a group can go there. Its friends make room; an officer and an enemy do not.
    fn is_free(&self, i: usize, cell: GridCell) -> bool {
        let taken = |(z, group): (usize, &Group)| {
            let friend = group.side == self.groups[i].side;
            group.is_active() && if friend { z != i && group.heart() == cell } else { group.cells.contains(&cell) }
        };
        !self.cover(cell).blocked && !self.groups.iter().enumerate().any(taken)
    }

    /// Cell by cell towards a place, or away from it. It stops in contact.
    fn march(&mut self, i: usize, place: GridCell, away: bool) {
        let mut left = self.groups[i].kind.rule().walk;
        while left > 1e-6 {
            let heart = self.groups[i].heart();
            if !away && self.groups[i].from(place) <= 1 {
                break;
            }
            let sign = if away { -1.0 } else { 1.0 };
            let worth = |cell: &GridCell| f64::from(steps(*cell, place)) * sign + self.cover(*cell).slow * SLOW_WEIGHT;
            let free = around(heart).filter(|cell| self.is_free(i, *cell));
            let Some(next) = free.min_by(|a, b| worth(a).total_cmp(&worth(b))) else { break };
            if !away && steps(next, place) > steps(heart, place) {
                break;
            }
            let cover = self.cover(next);
            if cover.slow > left + LAST_STEP {
                break;
            }
            self.groups[i].cells = vec![next];
            self.form(i);
            left -= cover.slow;
            if cover.stops_charge {
                break;
            }
        }
    }

    /// A big group takes the cells on each side of its officer, in line before the nearest enemy.
    fn form(&mut self, i: usize) {
        let heart = self.groups[i].heart();
        for (z, group) in self.groups.iter_mut().enumerate() {
            if z != i && group.heart() != heart {
                group.cells.retain(|cell| *cell != heart);
            }
        }
        let wanted = wanted(self.groups[i].count, self.cells_max);
        if wanted < 2 {
            return;
        }
        let enemy = self.nearest(i, self.enemies(i)).map(|j| self.closest_cell(i, j));
        let taken = |cell: &GridCell| {
            self.groups.iter().enumerate().any(|(z, group)| z != i && group.is_active() && group.cells.contains(cell))
        };
        let mut sides: Vec<GridCell> =
            around(heart).filter(|cell| self.is_free(i, *cell) && !taken(cell)).collect();
        // In line, or else behind, or else before.
        sides.sort_by_key(|cell| match enemy.map_or(0, |enemy| steps(*cell, enemy) - steps(heart, enemy)) {
            0 => 0,
            1.. => 1,
            _ => 2,
        });
        self.groups[i].cells.truncate(1);
        self.groups[i].cells.extend(sides.into_iter().take(wanted - 1));
    }

    fn note(&mut self, by: Option<usize>, on: Option<usize>, what: GroupWhat) {
        self.log.push(GroupEvent { turn: self.turn, by, on, what });
    }
}

fn wanted(count: u32, cells_max: usize) -> usize {
    (count.div_ceil(COMBAT.groups.spread.people_per_cell) as usize).clamp(1, cells_max)
}

fn versus(one: &Group, target: &Group, order: GroupOrder) -> f64 {
    let fits = |rule: &&Versus| {
        rule.who == one.kind
            && rule.order == order
            && rule.against == target.kind
            && rule.target_order.is_none_or(|order| order == target.order)
    };
    COMBAT.groups.versus.iter().filter(fits).map(|rule| rule.factor).product()
}

/// Among the missing of a side: the dead, the wounded, and those who ran and come back later.
pub fn toll(missing: u32) -> [u32; 3] {
    let rule = &COMBAT.groups.losses;
    let part = |part: f64| (f64::from(missing) * part).round_ties_even() as u32;
    let (dead, wounded) = (part(rule.dead), part(rule.wounded));
    [dead, wounded, missing.saturating_sub(dead + wounded)]
}

impl Fighter {
    /// Someone who would be the mean of all these.
    pub fn mean(of: &[Self]) -> Option<Self> {
        let count = of.len() as f64;
        let mean = |what: &dyn Fn(&Self) -> f64| of.iter().map(what).sum::<f64>() / count;
        let whole = |what: fn(&Self) -> i32| mean(&|one| f64::from(what(one))).round() as i32;
        let most = |what: &dyn Fn(&Self) -> bool| of.iter().filter(|one| what(one)).count() * 2 > of.len();
        let mut one = of.first()?.clone();
        one.stats = crate::people::Stats {
            vigor: whole(|one| one.stats.vigor),
            dexterity: whole(|one| one.stats.dexterity),
            perception: whole(|one| one.stats.perception),
            mind: whole(|one| one.stats.mind),
            will: whole(|one| one.stats.will),
            presence: whole(|one| one.stats.presence),
        };
        // As they are: those who were hurt before make it weaker.
        (one.max_life, one.max_breath) = (whole(|one| one.life).max(1), whole(|one| one.max_breath));
        one.level = mean(&|one| one.level);
        one.ranged_level = mean(&|one| one.ranged_level);
        (one.life, one.breath) = (one.max_life, one.max_breath);
        one.damage = mean(&|one| one.damage);
        one.armor = mean(&|one| one.armor);
        one.weight = mean(&|one| one.weight);
        one.shield = most(&|one| one.shield);
        one.bare_hands = most(&|one| one.bare_hands);
        one.ranged = most(&|one| one.ranged);
        Some(one)
    }
}

/// JSON has only words as keys.
mod pairs {
    use super::*;

    pub fn serialize<S: serde::Serializer>(map: &HashMap<GridCell, String>, to: S) -> Result<S::Ok, S::Error> {
        let mut pairs: Vec<_> = map.iter().collect();
        pairs.sort_by_key(|(cell, _)| (cell.q, cell.r));
        pairs.serialize(to)
    }

    pub fn deserialize<'a, D: serde::Deserializer<'a>>(from: D) -> Result<HashMap<GridCell, String>, D::Error> {
        Ok(Vec::deserialize(from)?.into_iter().collect())
    }
}
