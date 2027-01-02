//! A battle: the groups of two lords, or of one against raiders, on the cells of the map. Both
//! sides choose at the same time, then `shared::combat::Battle` plays the turn.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use shared::combat::{Battle, BattleStep, Command, Group, GroupOrder, GroupWhat, Posture, Reaction};
use shared::grid::GridCell;
use shared::protocol::combat::{BATTLE_REACH, BattleMsg, BattleStage, Choice, GroupView, OwnGroup};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, sleep};

use super::bands::{Army, Band, raiders, settle, steps};
use super::{Clocks, Combatant, Fights, Heard, TRIES, TRY_AGAIN, Talk};
use crate::database::tables::{ground_around, open_fight, save_turn, stop_fight};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::failed;

/// What work they had begins again after so many seconds: longer than most battles.
const PAUSE: u64 = 900;
/// The ground that is read around a battle: eight turns do not go further.
const GROUND: i32 = 18;
/// How far raiders come from, in cells.
const RAIDERS_FROM: i32 = 5;
const RAIDERS: &str = "Les pillards";

/// All that a battle needs to go on after a stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedBattle {
    pub battle: Battle,
    /// By side: one alone against raiders.
    pub players: Vec<u64>,
    /// Who leads each side.
    pub sides: [String; 2],
    /// The lords of the players, and whether they can fight.
    pub lords: Vec<(Combatant, bool)>,
    /// In the order of the groups.
    pub bands: Vec<Band>,
    cell: GridCell,
    /// What the players said, until they say otherwise.
    orders: Vec<Option<Command>>,
    /// The group that each lord fights with.
    beside: Vec<Option<usize>>,
}

pub(super) struct Clash {
    pub number: u64,
    heard: UnboundedReceiver<(usize, Heard)>,
    pub here: Vec<bool>,
    pub saved: SavedBattle,
    leaves: bool,
    /// The one who is called accepts.
    begins: bool,
    /// By side: their orders are given.
    ready: Vec<bool>,
    reaction: Option<Reaction>,
    /// Lines of the log already in the database.
    written: usize,
}

impl Talk for Clash {
    type Stage = BattleStage;

    fn here(&self) -> &[bool] {
        &self.here
    }

    fn heard(&mut self) -> &mut UnboundedReceiver<(usize, Heard)> {
        &mut self.heard
    }

    fn tell(&self, side: usize, stage: BattleStage) -> BridgeEvent {
        BridgeEvent::SendBattle { player_id: self.saved.players[side], battle: self.view(side, stage) }
    }

    fn hear(&mut self, (side, heard): (usize, Heard)) {
        let choice = match heard {
            Heard::Here(here) => {
                self.here[side] = here;
                if !here {
                    // Nobody leads them any more: each officer does as they are used to.
                    for i in 0..self.saved.bands.len() {
                        if self.is_of(i, side) {
                            self.saved.orders[i] = None;
                        }
                    }
                }
                return;
            }
            Heard::Choice(choice) => choice,
        };
        match choice {
            Choice::Leave => self.leaves = true,
            Choice::Turns(_) => self.begins |= side == 1,
            Choice::Ready => self.ready[side] = true,
            Choice::Group { group, order, target } if self.is_of(group, side) => {
                let battle = &self.saved.battle;
                let enemy = |j: &usize| battle.groups.get(*j).is_some_and(|one| one.is_active() && !self.is_of(*j, side));
                if battle.allowed(group).contains(&order) && target.as_ref().is_none_or(enemy) {
                    self.saved.orders[group] = Some((order, target));
                }
            }
            Choice::Beside(None) => self.saved.beside[side] = None,
            Choice::Beside(Some(group)) if self.is_of(group, side) => {
                if self.lord_able(side) && self.saved.battle.groups[group].holds() {
                    self.saved.beside[side] = Some(group);
                }
            }
            Choice::React { on, reaction } if self.is_of(on, side) => {
                if self.saved.battle.coming().is_some_and(|(_, struck)| struck == on) {
                    self.reaction = Some(reaction);
                }
            }
            _ => {}
        }
    }
}

impl Clash {
    fn new(live: &mut super::Live, saved: SavedBattle) -> Self {
        let (number, heard, here) = live.seat(&saved.players);
        Self {
            number,
            heard,
            ready: vec![false; here.len()],
            here,
            written: saved.battle.log.len(),
            saved,
            leaves: false,
            begins: false,
            reaction: None,
        }
    }

    fn is_of(&self, group: usize, side: usize) -> bool {
        self.saved.battle.groups.get(group).is_some_and(|one| usize::from(one.side) == side)
    }

    /// The lord of a side can still fight.
    fn lord_able(&self, side: usize) -> bool {
        self.saved.lords.get(side).is_some_and(|(_, able)| *able) && !self.saved.lord_fell(side)
    }

    fn is_ready(&self) -> bool {
        self.here.iter().zip(&self.ready).all(|(here, ready)| !here || *ready)
    }

    /// The side of a group has a player who is here and chooses.
    fn is_led(&self, group: usize) -> bool {
        self.here.get(usize::from(self.saved.battle.groups[group].side)) == Some(&true)
    }

    /// What a player may know. Nothing of what the other side will do, nor of who hides.
    fn view(&self, side: usize, stage: BattleStage) -> BattleMsg {
        let SavedBattle { battle, sides, bands, cell, orders, beside, .. } = &self.saved;
        let commands = self.saved.commands();
        let hides = |i: usize| !self.is_of(i, side) && battle.is_hidden(i);
        let chooses = matches!(stage, BattleStage::Choose { .. });
        // What one can expect of the others: that they come.
        let guess = |i: usize| if self.is_of(i, side) { self.saved.posture(i) } else { Posture::Aggressive };
        let postures: Vec<Posture> = (0..bands.len()).map(guess).collect();
        let guess = |i: usize| if self.is_of(i, side) { commands[i] } else { battle.habit(i, Posture::Aggressive) };
        let expected: Vec<Command> = (0..bands.len()).map(guess).collect();
        let groups = battle.groups.iter().zip(bands).enumerate().map(|(i, (group, band))| {
            let ours = self.is_of(i, side);
            let hidden = hides(i);
            GroupView {
                side: group.side,
                name: if hidden { String::new() } else { band.name.clone() },
                face: band.face.clone().filter(|_| !hidden),
                kind: Some(group.kind).filter(|_| !hidden),
                shields: group.body.shield,
                count: Some(group.count).filter(|_| !hidden),
                first: if hidden { 0 } else { group.first },
                cells: group.cells.clone(),
                officer: group.officer.is_some(),
                lord: ours && beside.get(side) == Some(&Some(i)),
                routs: group.routs,
                active: group.is_active(),
                ours: ours.then(|| OwnGroup {
                    morale: group.morale as f32,
                    allowed: battle.allowed(i),
                    order: commands[i].0,
                    target: commands[i].1,
                    chosen: orders[i].is_some(),
                    risk: if chooses && group.holds() && self.lord_able(side) {
                        battle.risk(i, &expected, &postures) as f32
                    } else {
                        0.0
                    },
                }),
            }
        });
        // Nobody knows the orders of the others: as if they held.
        let known = |i: usize| if self.is_of(i, side) { commands[i].0 } else { GroupOrder::Hold };
        let known: Vec<GroupOrder> = (0..bands.len()).map(known).collect();
        let order = battle.likely_order(&known).into_iter().filter(|(i, _)| !hides(*i));
        let mut ground: Vec<(GridCell, String)> = battle.ground.iter().map(|(at, slug)| (*at, slug.clone())).collect();
        ground.sort_by_key(|(at, _)| (at.q, at.r));
        let now = battle.log.iter().filter(|event| event.turn == battle.turn);
        BattleMsg {
            id: self.number,
            cell: *cell,
            mine: side as u8,
            sides: sides.clone(),
            turn: battle.turn,
            stage,
            groups: groups.collect(),
            order: order.map(|(i, quick)| (i, quick as f32)).collect(),
            log: now.cloned().collect(),
            ground,
            lord_able: self.lord_able(side),
        }
    }
}

impl SavedBattle {
    /// Everyone who is in it, with their side: the members of the groups, and the lords.
    fn everyone(&self) -> Vec<(u64, u8)> {
        let members = self.bands.iter().zip(&self.battle.groups);
        let members = members.flat_map(|(band, group)| band.members.iter().map(|one| (one.unit, group.side)));
        members.chain(self.lords.iter().enumerate().map(|(side, (lord, _))| (lord.unit, side as u8))).collect()
    }

    /// What a group is used to: raiders come, others do as their officer.
    fn posture(&self, i: usize) -> Posture {
        self.bands[i].posture
    }

    /// What each group does now: as the player said, or as it is used to.
    fn commands(&self) -> Vec<Command> {
        let battle = &self.battle;
        let command = |i: usize| {
            let usual = battle.habit(i, self.posture(i));
            match self.orders[i] {
                Some((GroupOrder::Hold, _)) => (GroupOrder::Hold, None),
                Some((order, target)) => {
                    let there = target.filter(|j| battle.groups[*j].is_active());
                    (order, there.or(usual.1))
                }
                None => usual,
            }
        };
        (0..self.bands.len()).map(command).collect()
    }

    /// The lord of this side was wounded in the battle.
    pub fn lord_fell(&self, side: usize) -> bool {
        let fell = |event: &&shared::combat::GroupEvent| event.what == GroupWhat::Commander;
        let sides = self.battle.log.iter().filter(fell).filter_map(|event| event.on);
        sides.into_iter().any(|on| usize::from(self.battle.groups[on].side) == side)
    }
}

impl Fights {
    /// The lord of a player calls another one to battle, each with the groups around them.
    pub async fn call_to_battle(self: &Arc<Self>, player: u64, rival: u64) {
        match self.call(player, rival).await {
            Ok(clash) => {
                let fights = self.clone();
                tokio::spawn(async move { fights.wait_for_battle(clash).await });
            }
            Err(reason) => self.people.bridge_sender.send(BridgeEvent::SendActionError { player_id: player, reason }),
        }
    }

    async fn call(&self, player: u64, rival: u64) -> Result<Clash, String> {
        if player == rival {
            return Err("Un seigneur ne se fait pas la guerre".into());
        }
        let saved = self.line_up(&[player, rival]).await?;
        let mut live = self.live.lock().await;
        if !live.here.contains(&rival) {
            return Err(format!("{} n'est pas là pour répondre", saved.sides[1]));
        }
        for (side, whose) in [player, rival].iter().enumerate() {
            if live.is_taken(*whose) {
                return Err(format!("{} a déjà un combat", saved.sides[side]));
            }
        }
        Ok(Clash::new(&mut live, saved))
    }

    async fn line_up(&self, players: &[u64; 2]) -> Result<SavedBattle, String> {
        let [one, other] = [self.army(players[0], 0).await?, self.army(players[1], 1).await?];
        if steps(one.cell, other.cell) > BATTLE_REACH {
            return Err(format!("{} est trop loin : il faut être à {BATTLE_REACH} cases au plus", other.name));
        }
        let (cell, sides) = (other.cell, [one.name.clone(), other.name.clone()]);
        self.field(cell, sides, vec![one, other], Vec::new()).await
    }

    async fn field(
        &self,
        cell: GridCell,
        sides: [String; 2],
        armies: Vec<Army>,
        raiders: Vec<(Band, Group)>,
    ) -> Result<SavedBattle, String> {
        let mut db = self.pool().acquire().await.map_err(failed)?;
        let ground = ground_around(&mut db, cell, GROUND).await.map_err(failed)?;
        drop(db);
        let (mut players, mut lords, mut all) = (Vec::new(), Vec::new(), Vec::new());
        for army in armies {
            players.push(army.player);
            lords.push((army.lord, army.able));
            all.extend(army.bands);
        }
        all.extend(raiders);
        let (bands, mut groups): (Vec<Band>, Vec<Group>) = all.into_iter().unzip();
        settle(&mut groups, &ground)?;
        Ok(SavedBattle {
            orders: vec![None; bands.len()],
            beside: vec![None; players.len()],
            battle: Battle::new(groups, ground, i64::from(rand::random::<u32>())),
            players,
            sides,
            lords,
            bands,
            cell,
        })
    }

    async fn wait_for_battle(self: &Arc<Self>, mut clash: Clash) {
        let until = Instant::now() + self.clocks.challenge;
        let done = |c: &Clash| c.leaves || c.begins || c.here.contains(&false);
        let stage = |_: &Clash, _, seconds| BattleStage::Challenge { seconds };
        self.listen(&mut clash, until, self.clocks.slack, stage, done).await;
        let [one, other] = clash.saved.sides.clone();
        let why = match &clash {
            c if c.here.contains(&false) => Err("La bataille n'a pas lieu : l'un des deux est parti.".into()),
            c if c.leaves => Err(format!("La bataille entre {one} et {other} n'a pas lieu.")),
            c if !c.begins => Err(format!("{other} n'a pas répondu à {one}.")),
            // They may have moved, or changed arms, in the meantime.
            c => self.line_up(&[c.saved.players[0], c.saved.players[1]]).await,
        };
        match why {
            Ok(now) => clash.saved = now,
            Err(reason) => return self.call_off(&clash, reason).await,
        }
        self.join_battle(clash).await;
    }

    async fn call_off(&self, clash: &Clash, reason: String) {
        self.leave_open(clash.number, clash, BattleStage::Over { won: false, report: vec![reason] }).await;
    }

    /// For trials: raiders come near the lord of a player who has groups there.
    pub async fn raid(self: &Arc<Self>, player: u64, count: u32) {
        let prepared = async {
            let army = self.army(player, 0).await?;
            let from = GridCell { q: army.cell.q + RAIDERS_FROM, r: army.cell.r };
            let sides = [army.name.clone(), RAIDERS.to_string()];
            self.field(army.cell, sides, vec![army], raiders(count, from)).await
        };
        match prepared.await {
            Ok(saved) => {
                let mut live = self.live.lock().await;
                if live.is_taken(player) {
                    return;
                }
                let clash = Clash::new(&mut live, saved);
                drop(live);
                self.join_battle(clash).await;
            }
            Err(reason) => tracing::info!("No raid on player {player}: {reason}"),
        }
    }

    /// Nobody works nor leaves any more, until it is over.
    async fn join_battle(self: &Arc<Self>, clash: Clash) {
        let SavedBattle { battle, players, cell, .. } = &clash.saved;
        let units = clash.saved.everyone();
        let (seed, rival) = (battle.dice().seed(), players.get(1).copied());
        let id = match open_fight(self.pool(), "battle", players[0], rival, seed, *cell, &units, &clash.saved).await {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("A battle did not begin: {e}");
                return self.call_off(&clash, "La bataille n'a pas lieu.".into()).await;
            }
        };
        let units: Vec<u64> = units.iter().map(|(id, _)| *id).collect();
        let until = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs()) + PAUSE;
        self.people.go_home(&units, until).await;
        let (number, fights) = (clash.number, self.clone());
        self.carry_on(id, number, async move { fights.wage(id, clash).await }).await;
    }

    pub(super) async fn resume_battle(self: &Arc<Self>, id: i64, saved: SavedBattle) {
        let mut clash = Clash::new(&mut *self.live.lock().await, saved);
        self.wait_for_players(&mut clash).await;
        let (number, fights) = (clash.number, self.clone());
        self.carry_on(id, number, async move { fights.wage(id, clash).await }).await;
    }

    async fn wage(&self, id: i64, mut clash: Clash) {
        let c = &mut clash;
        loop {
            match c.saved.battle.step() {
                BattleStep::Over => break,
                BattleStep::TurnOver => {
                    self.write_battle(id, c).await;
                    while let Ok(heard) = c.heard.try_recv() {
                        c.hear(heard);
                    }
                    self.choose_orders(c).await;
                }
                BattleStep::React { by, on, order, choices } => {
                    c.reaction = None;
                    let usual = c.saved.battle.usual();
                    if c.is_led(on) {
                        let battle = &c.saved.battle;
                        let odds = choices.iter().filter_map(|one| Some((*one, battle.odds_now(*one)? as f32)));
                        let odds: Vec<(Reaction, f32)> = odds.collect();
                        let until = Instant::now() + self.clocks.react;
                        let stage = |c: &Clash, side, seconds| match c.is_of(on, side) {
                            true => BattleStage::React { seconds, by, on, order, choices: odds.clone(), usual },
                            false => BattleStage::Watch { seconds, by, on, order },
                        };
                        let done = |c: &Clash| c.reaction.is_some() || !c.is_led(on);
                        self.listen(c, until, self.clocks.slack, stage, done).await;
                    }
                    let reaction = c.reaction.take().filter(|one| choices.contains(one));
                    c.saved.battle.react(reaction.or(usual).unwrap_or(Reaction::Brace));
                }
            }
        }
        self.write_battle(id, c).await;
        for left in (0..TRIES).rev() {
            match self.end_battle(id, &clash).await {
                Ok((winner, report)) => {
                    self.live.lock().await.open.remove(&clash.number);
                    for side in 0..clash.here.len() {
                        self.show(&clash, side, BattleStage::Over { won: winner == Some(side), report: report.clone() });
                    }
                    return;
                }
                Err(e) => tracing::error!("The end of battle {id} is not written: {e}"),
            }
            if left > 0 {
                sleep(TRY_AGAIN).await;
            }
        }
        if let Err(e) = stop_fight(self.pool(), id).await {
            tracing::error!("Battle {id} is not closed: {e}");
        }
        self.call_off(&clash, "La bataille s'arrête là.".into()).await;
    }

    /// Both sides give their orders at the same time, then the turn is played.
    async fn choose_orders(&self, c: &mut Clash) {
        c.ready.fill(false);
        if c.anyone() {
            let of = |side: u8| c.saved.battle.groups.iter().filter(|one| one.side == side && one.holds()).count();
            let more = of(0).max(if c.here.len() > 1 { of(1) } else { 0 }) as u32;
            let Clocks { battle, group, most, .. } = self.clocks;
            let until = Instant::now() + (battle + group * more).min(most);
            let stage = |c: &Clash, side: usize, seconds| BattleStage::Choose { seconds, ready: c.ready[side] };
            self.listen(c, until, self.clocks.slack, stage, Clash::is_ready).await;
        }
        let commands = c.saved.commands();
        for i in 0..c.saved.bands.len() {
            let side = usize::from(c.saved.battle.groups[i].side);
            let with = c.saved.beside.get(side) == Some(&Some(i)) && c.lord_able(side);
            c.saved.battle.groups[i].joined(with);
        }
        c.saved.battle.plan(&commands);
    }

    async fn write_battle(&self, id: i64, c: &mut Clash) {
        let battle = &c.saved.battle;
        let events = &battle.log[c.written..];
        let orders: Vec<(usize, Command)> =
            c.saved.orders.iter().enumerate().filter_map(|(i, order)| Some((i, (*order)?))).collect();
        match save_turn(self.pool(), id, battle.turn, &orders, &events, &c.saved).await {
            Ok(()) => c.written = battle.log.len(),
            // The next one writes them too.
            Err(e) => tracing::error!("A turn of battle {id} is not written: {e}"),
        }
    }
}
