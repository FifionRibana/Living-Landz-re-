//! The fights: how they begin, the clocks, and what they leave. `shared::combat` resolves every
//! blow. Each fight has its own task and its own queue: nothing else must make a player lose a turn.

mod battle;
mod bands;
mod duel;
mod ending;
mod muster;
mod toll;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use shared::combat::{Action, Fight, Order, Reaction, Step};
use shared::grid::GridCell;
use shared::protocol::combat::{Choice, Duel, Duelist, FightChoiceMsg, FightMsg, FighterView, SetStanceMsg, Stage};
use shared::wildlife::Meeting;
use tokio::sync::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep, timeout_at};

use crate::action_processor::ActionProcessor;
use crate::database::tables::{open_fight, running_fights, save_stance, save_turn, stop_fight, untold_fights, who_fights, who_surveys};
use crate::networking::server::bridge::BridgeEvent;
use crate::wildlife::Deed;
use crate::work::failed;

/// A fight that nobody wins by then is over: the beasts go.
const MOST_TURNS: u32 = 60;
/// Lines of the log that a player is told again each time.
const LINES: usize = 24;
/// How often an end that the database refuses is tried again, and how long after.
const TRIES: u32 = 5;
const TRY_AGAIN: Duration = Duration::from_secs(10);

/// When the raiders of `DEV_RAID` come, once the player is here.
const RAID_AFTER: Duration = Duration::from_secs(30);

/// How long players have to choose.
#[derive(Debug, Clone, Copy)]
pub struct Clocks {
    /// Before the fight, for a turn, and for a blow that comes.
    pub offer: Duration,
    pub choose: Duration,
    pub react: Duration,
    /// In a battle: for a turn, for each group more, and at most.
    pub battle: Duration,
    pub group: Duration,
    pub most: Duration,
    /// For the network, never shown.
    pub slack: Duration,
    /// For a lord to accept a duel.
    pub challenge: Duration,
    /// A second of a fight where nobody waits.
    pub second: Duration,
    /// For a player to come back after a stop of the server.
    pub back: Duration,
}

impl Default for Clocks {
    fn default() -> Self {
        Self {
            offer: Duration::from_secs(15),
            choose: Duration::from_secs(15),
            react: Duration::from_secs(6),
            battle: Duration::from_secs(15),
            group: Duration::from_secs(8),
            most: Duration::from_secs(60),
            slack: Duration::from_millis(500),
            challenge: Duration::from_secs(60),
            second: Duration::from_secs(1),
            back: Duration::from_secs(60),
        }
    }
}

pub struct Fights {
    pub people: Arc<ActionProcessor>,
    clocks: Clocks,
    live: Mutex<Live>,
}

#[derive(Default)]
struct Live {
    last: u64,
    /// The players who are here.
    here: HashSet<u64>,
    /// By the number that players know them by.
    open: HashMap<u64, Open>,
}

struct Open {
    /// By side: one against beasts or raiders, two against each other.
    players: Vec<u64>,
    /// What a side says.
    queue: UnboundedSender<(usize, Heard)>,
}

enum Heard {
    Choice(Choice),
    /// The player came, or left.
    Here(bool),
}

/// Someone of a player, with what they fight with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Combatant {
    unit: u64,
    name: String,
    lord: bool,
    /// What they fight with, in words.
    arms: String,
    /// Their life when it began.
    life: i32,
    weapon: Option<u64>,
    shield: Option<u64>,
    armor: Vec<u64>,
}

/// All that a fight needs to go on after a stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Saved {
    fight: Fight,
    /// By side.
    players: Vec<u64>,
    /// At the first places of the fight; the beasts come after.
    people: Vec<Combatant>,
    against: Against,
    cell: GridCell,
    turns: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Against {
    Beasts {
        species: i16,
        foe: String,
        /// When work begins again, in seconds since 1970.
        until: f64,
    },
    /// What the screen shows of the two lords.
    Lords(Vec<Duelist>),
}

/// What a fight and a battle share: players who are there or not, who speak and are told.
trait Talk {
    type Stage: Clone;
    fn here(&self) -> &[bool];
    fn heard(&mut self) -> &mut UnboundedReceiver<(usize, Heard)>;
    fn hear(&mut self, said: (usize, Heard));
    /// What the player of this side may know.
    fn tell(&self, side: usize, stage: Self::Stage) -> BridgeEvent;

    fn anyone(&self) -> bool {
        self.here().contains(&true)
    }
}

/// A fight and its players, as long as it lasts.
struct Session {
    number: u64,
    heard: UnboundedReceiver<(usize, Heard)>,
    /// Who is here, by side.
    here: Vec<bool>,
    saved: Saved,
    leaves: bool,
    /// The player said how they want to fight, or accepts the duel.
    begins: bool,
    orders: HashMap<usize, Order>,
    reaction: Option<Reaction>,
    /// Lines of the log already in the database.
    written: usize,
    /// The orders of the players in this turn, to be written with it.
    given: Vec<(usize, Order)>,
}

impl Talk for Session {
    type Stage = Stage;

    fn here(&self) -> &[bool] {
        &self.here
    }

    fn heard(&mut self) -> &mut UnboundedReceiver<(usize, Heard)> {
        &mut self.heard
    }

    fn tell(&self, side: usize, stage: Stage) -> BridgeEvent {
        BridgeEvent::SendFight { player_id: self.saved.players[side], fight: self.view(side, stage) }
    }

    fn hear(&mut self, (side, heard): (usize, Heard)) {
        let choice = match heard {
            Heard::Here(here) => return self.here[side] = here,
            Heard::Choice(choice) => choice,
        };
        let duel = self.is_duel();
        let Saved { fight, people, turns, .. } = &mut self.saved;
        let theirs = |fight: &Fight, place: usize| place < people.len() && usize::from(fight.fighters[place].side) == side;
        match choice {
            Choice::Leave => self.leaves = true,
            // A duel goes by turns, and only the one who is challenged accepts it.
            Choice::Turns(_) if duel => self.begins |= side == 1,
            Choice::Turns(wanted) => (*turns, self.begins) = (wanted, true),
            Choice::Order { by, action, target } => {
                // No beast takes prisoners.
                let can = theirs(fight, by) && (duel || action != Action::Yield);
                if can && fight.fighters[by].stands() && fight.fighters[by].allowed().contains(&action) {
                    self.orders.insert(by, Order { action, target });
                }
            }
            Choice::React { on, reaction } => {
                if !theirs(fight, on) {
                    return;
                }
                if fight.coming().is_some_and(|(_, struck)| struck == on) {
                    self.reaction = Some(reaction);
                } else {
                    fight.fighters[on].habit = reaction;
                }
            }
            // Those of a battle.
            Choice::Group { .. } | Choice::Beside(_) | Choice::Ready => {}
        }
    }
}

impl Session {
    fn is_duel(&self) -> bool {
        matches!(self.saved.against, Against::Lords(_))
    }

    fn side_of(&self, place: usize) -> usize {
        self.saved.fight.fighters[place].side.into()
    }

    /// Whether someone has to be waited for.
    fn by_turns(&self) -> bool {
        self.anyone() && self.saved.turns
    }

    /// Whether the player of this one is here and chooses. A beast has none.
    fn is_led(&self, place: usize) -> bool {
        place < self.saved.people.len() && self.saved.turns && self.here[self.side_of(place)]
    }

    /// Whether everyone here has chosen.
    fn is_ready(&self) -> bool {
        let here = (0..self.here.len()).filter(|side| self.here[*side]);
        here.flat_map(|side| self.choosing(side)).all(|(.., chose)| chose)
    }

    /// Those of a side who have to choose, and whether each of them did. No one else is told.
    fn choosing(&self, side: usize) -> Vec<(usize, Vec<Action>, bool)> {
        let Saved { fight, people, .. } = &self.saved;
        let theirs = (0..people.len()).filter(|i| self.side_of(*i) == side);
        let standing = theirs.filter(|i| fight.fighters[*i].stands());
        standing
            .map(|i| {
                let mut actions = fight.fighters[i].allowed();
                actions.retain(|action| self.is_duel() || *action != Action::Yield);
                (i, actions, self.orders.contains_key(&i))
            })
            .collect()
    }

    /// What the player of this side may know.
    fn view(&self, side: usize, stage: Stage) -> FightMsg {
        let Saved { fight, people, cell, against, .. } = &self.saved;
        let fighters = fight.fighters.iter().enumerate().map(|(i, one)| {
            let person = people.get(i);
            FighterView {
                unit_id: person.map(|person| person.unit),
                name: person.map(|person| person.name.clone()).unwrap_or_default(),
                foe: one.foe.clone(),
                life: one.life.max(0),
                max_life: one.max_life,
                breath: (f64::from(one.breath.max(0)) * 5.0 / f64::from(one.max_breath)).ceil() as u8,
                stands: one.stands(),
                habit: Some(one.habit).filter(|_| usize::from(one.side) == side),
            }
        });
        let rank = fight.log.len().saturating_sub(LINES);
        FightMsg {
            id: self.number,
            cell: *cell,
            fighters: fighters.collect(),
            turn: fight.turn,
            stage,
            dangerous: fight.is_dangerous(side as u8),
            log: fight.log[rank..].to_vec(),
            rank,
            duel: match against {
                Against::Beasts { .. } => None,
                // Each side has one place.
                Against::Lords(lords) => Some(Duel { mine: side, lords: lords.clone(), first: fight.quickest() }),
            },
        }
    }
}

impl Fights {
    pub fn new(people: Arc<ActionProcessor>, clocks: Clocks) -> Self {
        Self { people, clocks, live: Mutex::default() }
    }

    fn pool(&self) -> &sqlx::PgPool {
        &self.people.db_tables.pool
    }

    /// People met a herd: a fight may begin.
    pub async fn meet(self: &Arc<Self>, deed: Deed) {
        let Deed::Met { species, meeting, .. } = &deed else { return };
        let foe = self.people.game_state.species.iter().find(|one| one.id == *species);
        let fierce = foe.is_some_and(|one| shared::combat::COMBAT.foe(&one.slug).is_some());
        if !fierce || !meeting.stops_work() {
            return self.people.meet(&deed).await;
        }
        let fights = self.clone();
        tokio::spawn(async move {
            if let Err(e) = fights.encounter(&deed).await {
                tracing::error!("A fight did not begin: {e}");
                fights.people.meet(&deed).await;
            }
        });
    }

    /// A hungry pack attacks, unless the player calls their people home. People step back before a
    /// bear, unless the player wants to fight.
    async fn encounter(self: &Arc<Self>, deed: &Deed) -> Result<(), String> {
        let Deed::Met { meeting, player, .. } = deed else { return Ok(()) };
        let attacks = *meeting == Meeting::TheyFollow;
        let here = self.live.lock().await.here.contains(player);
        if !attacks && !here {
            self.people.meet(deed).await;
            return Ok(());
        }
        let Some(saved) = self.muster(deed).await? else { return Ok(()) };
        let mut session = self.open(&mut *self.live.lock().await, saved);
        if session.anyone() {
            let until = Instant::now() + self.clocks.offer;
            let stage = |_: &Session, _, seconds| Stage::Offer { fights: attacks, seconds };
            self.listen(&mut session, until, self.clocks.slack, stage, |s| s.leaves || s.begins).await;
        }
        if session.leaves || !(attacks || session.begins) {
            self.close(&session, Stage::Over { won: false, report: Vec::new() }).await;
            self.people.meet(deed).await;
            return Ok(());
        }
        // They may have changed arms, or left, in the meantime.
        let Some(now) = self.muster(deed).await? else {
            self.close(&session, Stage::Over { won: false, report: Vec::new() }).await;
            return Ok(());
        };
        session.saved = Saved { turns: session.saved.turns, ..now };
        let until = if let Against::Beasts { until, .. } = session.saved.against { until as u64 } else { 0 };
        self.begin(session, until).await
    }

    /// Nobody works any more, before this time at least.
    async fn begin(self: &Arc<Self>, session: Session, until: u64) -> Result<(), String> {
        let Saved { fight, players, people, cell, .. } = &session.saved;
        let units: Vec<(u64, u8)> = people.iter().zip(&fight.fighters).map(|(one, it)| (one.unit, it.side)).collect();
        let rival = players.get(1).copied();
        let kind = if rival.is_some() { "duel" } else { "beast" };
        let id = match open_fight(self.pool(), kind, players[0], rival, fight.seed(), *cell, &units, &session.saved).await {
            Ok(id) => id,
            Err(e) => {
                self.close(&session, Stage::Over { won: false, report: Vec::new() }).await;
                return Err(failed(e));
            }
        };
        let units: Vec<u64> = units.iter().map(|(id, _)| *id).collect();
        self.people.go_home(&units, until).await;
        let (number, fights) = (session.number, self.clone());
        self.carry_on(id, number, async move { fights.fight(id, session).await }).await;
        Ok(())
    }

    /// The fights that the last stop cut short go on where they were.
    pub async fn resume(self: &Arc<Self>) -> Result<usize, sqlx::Error> {
        let running = running_fights(self.pool()).await?;
        let count = running.len();
        for (id, kind, state) in running {
            let fights = self.clone();
            let read = if kind == "battle" {
                serde_json::from_str(&state).map(|saved| drop(tokio::spawn(async move { fights.resume_battle(id, saved).await })))
            } else {
                serde_json::from_str(&state).map(|saved| drop(tokio::spawn(async move { fights.resume_fight(id, saved).await })))
            };
            if let Err(e) = read {
                tracing::error!("Fight {id} cannot be read: it stops there, and nobody is hurt: {e}");
                stop_fight(self.pool(), id).await?;
            }
        }
        Ok(count)
    }

    async fn resume_fight(self: &Arc<Self>, id: i64, saved: Saved) {
        let mut session = self.open(&mut *self.live.lock().await, saved);
        self.wait_for_players(&mut session).await;
        let (number, fights) = (session.number, self.clone());
        self.carry_on(id, number, async move { fights.fight(id, session).await }).await;
    }

    async fn wait_for_players(&self, session: &mut impl Talk) {
        let back = Instant::now() + self.clocks.back;
        while session.here().contains(&false) {
            match timeout_at(back, session.heard().recv()).await {
                Ok(Some(heard)) => session.hear(heard),
                _ => break,
            }
        }
    }

    /// Whatever happens, people come out of it.
    async fn carry_on(&self, id: i64, number: u64, fight: impl Future<Output = ()> + Send + 'static) {
        if let Err(e) = tokio::spawn(fight).await {
            tracing::error!("Fight {id} broke: {e}");
            self.live.lock().await.open.remove(&number);
            if let Err(e) = stop_fight(self.pool(), id).await {
                tracing::error!("Fight {id} is not closed: {e}");
            }
        }
    }

    fn open(&self, live: &mut Live, saved: Saved) -> Session {
        let (number, heard, here) = live.seat(&saved.players);
        let written = saved.fight.log.len();
        Session {
            number,
            heard,
            here,
            saved,
            leaves: false,
            begins: false,
            orders: HashMap::new(),
            reaction: None,
            written,
            given: Vec::new(),
        }
    }

    async fn close(&self, session: &Session, stage: Stage) {
        self.leave_open(session.number, session, stage).await;
    }

    async fn leave_open<T: Talk>(&self, number: u64, session: &T, stage: T::Stage) {
        self.live.lock().await.open.remove(&number);
        for side in 0..session.here().len() {
            self.show(session, side, stage.clone());
        }
    }

    fn show<T: Talk>(&self, session: &T, side: usize, stage: T::Stage) {
        if session.here()[side] {
            self.people.bridge_sender.send(session.tell(side, stage));
        }
    }

    /// Hears the players until a time, or until `done`, and shows each of them where it stands. What
    /// one says is shown to them alone: the other must not even know that they spoke.
    async fn listen<T: Talk>(
        &self,
        session: &mut T,
        until: Instant,
        slack: Duration,
        stage: impl Fn(&T, usize, f32) -> T::Stage,
        done: impl Fn(&T) -> bool,
    ) {
        let left = || until.saturating_duration_since(Instant::now()).as_secs_f32();
        for side in 0..session.here().len() {
            self.show(session, side, stage(session, side, left()));
        }
        while session.anyone() && !done(session) {
            let Ok(Some((side, heard))) = timeout_at(until + slack, session.heard().recv()).await else { return };
            session.hear((side, heard));
            self.show(session, side, stage(session, side, left()));
        }
    }

    async fn fight(&self, id: i64, mut session: Session) {
        let s = &mut session;
        // What second of the fight it was, and when.
        let mut clock: Option<(Instant, f64)> = None;
        loop {
            match s.saved.fight.step() {
                Step::Over => break,
                Step::TurnOver => {
                    self.write(id, s).await;
                    if s.saved.fight.turn >= MOST_TURNS {
                        break;
                    }
                    while let Ok(heard) = s.heard.try_recv() {
                        s.hear(heard);
                    }
                    if s.by_turns() {
                        clock = None;
                        self.turn(s).await;
                    }
                    // They may have changed their mind, or left.
                    if !s.by_turns() && !s.saved.fight.is_continuous() {
                        s.saved.fight.run_on();
                    }
                }
                Step::Act { by, at } => {
                    if s.anyone() {
                        let (began, first) = *clock.get_or_insert((Instant::now(), at));
                        let until = began + self.clocks.second.mul_f64((at - first).max(0.0));
                        self.listen(s, until, Duration::ZERO, |_, _, _| Stage::Continuous, |_| false).await;
                    } else {
                        clock = None;
                    }
                    let order = s.orders.remove(&by);
                    s.given.extend(order.map(|order| (by, order)));
                    let order = order.unwrap_or_else(|| s.saved.fight.habit(by));
                    s.saved.fight.order(order);
                }
                Step::React { by, on, action, choices } => {
                    s.reaction = None;
                    let usual = s.saved.fight.fighters[on].usual(&choices);
                    if s.is_led(on) {
                        let odds = choices.iter().filter_map(|one| Some((*one, s.saved.fight.odds_now(*one)? as f32)));
                        let odds: Vec<(Reaction, f32)> = odds.collect();
                        let until = Instant::now() + self.clocks.react;
                        let struck = s.side_of(on);
                        let stage = |_: &Session, side, seconds| match side == struck {
                            true => Stage::React { seconds, by, on, action, choices: odds.clone(), usual },
                            false => Stage::Watch { seconds, by, on, action },
                        };
                        let done = |s: &Session| s.reaction.is_some() || !s.is_led(on);
                        self.listen(s, until, self.clocks.slack, stage, done).await;
                    }
                    let reaction = s.reaction.take().filter(|one| choices.contains(one));
                    s.saved.fight.react(reaction.or(usual));
                }
            }
        }
        self.write(id, s).await;
        for left in (0..TRIES).rev() {
            match self.end(id, &session).await {
                Ok((winner, report)) => {
                    self.live.lock().await.open.remove(&session.number);
                    for side in 0..session.here.len() {
                        self.show(&session, side, Stage::Over { won: winner == Some(side), report: report.clone() });
                    }
                    return;
                }
                Err(e) => tracing::error!("The end of fight {id} is not written: {e}"),
            }
            if left > 0 {
                sleep(TRY_AGAIN).await;
            }
        }
        if let Err(e) = stop_fight(self.pool(), id).await {
            tracing::error!("Fight {id} is not closed: {e}");
        }
        self.close(&session, Stage::Over { won: false, report: Vec::new() }).await;
    }

    /// Everyone chooses, then the turn is played. Those who do not choose follow their posture.
    async fn turn(&self, s: &mut Session) {
        s.orders.clear();
        let until = Instant::now() + self.clocks.choose;
        let done = |s: &Session| !s.saved.turns || s.is_ready();
        let stage = |s: &Session, side, seconds| Stage::Choose { seconds, who: s.choosing(side) };
        self.listen(s, until, self.clocks.slack, stage, done).await;
        if !s.by_turns() {
            return;
        }
        let fight = &mut s.saved.fight;
        let mut orders = Vec::new();
        for i in 0..fight.fighters.len() {
            let chosen = s.orders.remove(&i);
            s.given.extend(chosen.map(|order| (i, order)));
            orders.push(match chosen {
                Some(order) => order,
                None if fight.fighters[i].stands() => fight.habit(i),
                None => Order { action: Action::Guard, target: None },
            });
        }
        fight.plan(&orders);
    }

    async fn write(&self, id: i64, s: &mut Session) {
        let fight = &s.saved.fight;
        let events = &fight.log[s.written..];
        let Some(last) = events.last() else { return };
        match save_turn(self.pool(), id, last.turn, &s.given, &events, &s.saved).await {
            Ok(()) => (s.written, s.given) = (fight.log.len(), Vec::new()),
            // The next one writes them too.
            Err(e) => tracing::error!("A turn of fight {id} is not written: {e}"),
        }
    }

    // ---------- Players ----------

    /// A player is here: they see their fights, and learn what happened without them.
    pub async fn watch(self: &Arc<Self>, player: u64) {
        self.tell(player, true).await;
        self.people.show_troops(player).await;
        if let Some(count) = self.people.dev_config.raid {
            let fights = self.clone();
            tokio::spawn(async move {
                sleep(RAID_AFTER).await;
                fights.raid(player, count).await;
            });
        }
        match untold_fights(self.pool(), player).await {
            Ok(reports) => {
                for report in reports.iter().filter(|report| !report.is_empty()) {
                    let reason = report.join(" ");
                    self.people.bridge_sender.send(BridgeEvent::SendActionError { player_id: player, reason });
                }
            }
            Err(e) => tracing::error!("The fights of player {player} are not told: {e}"),
        }
    }

    pub async fn leave(&self, player: u64) {
        self.tell(player, false).await;
    }

    async fn tell(&self, player: u64, is_here: bool) {
        let mut live = self.live.lock().await;
        if is_here {
            live.here.insert(player);
        } else {
            live.here.remove(&player);
        }
        for open in live.open.values() {
            open.hears(player, Heard::Here(is_here));
        }
    }

    pub async fn hear(&self, player: u64, msg: FightChoiceMsg) {
        if let Some(open) = self.live.lock().await.open.get(&msg.id) {
            open.hears(player, Heard::Choice(msg.choice));
        }
    }
}

impl Live {
    /// Whether this player already fights another one.
    fn is_taken(&self, player: u64) -> bool {
        self.open.values().any(|open| open.players.len() > 1 && open.players.contains(&player))
    }

    /// A place for these players: its number, what they say, and who is here.
    fn seat(&mut self, players: &[u64]) -> (u64, UnboundedReceiver<(usize, Heard)>, Vec<bool>) {
        let (queue, heard) = unbounded_channel();
        self.last += 1;
        self.open.insert(self.last, Open { players: players.into(), queue });
        (self.last, heard, players.iter().map(|player| self.here.contains(player)).collect())
    }
}

impl Open {
    /// Nothing from a player who is not in it.
    fn hears(&self, player: u64, heard: Heard) {
        if let Some(side) = self.players.iter().position(|whose| *whose == player) {
            let _ = self.queue.send((side, heard));
        }
    }
}

impl ActionProcessor {
    /// Nobody does anything else in a fight.
    pub(crate) async fn check_no_fight(&self, unit_ids: &[u64]) -> Result<(), String> {
        match who_fights(&self.db_tables.pool, unit_ids).await.map_err(failed)? {
            Some(name) => Err(format!("{name} se bat : attendez la fin du combat")),
            None => Ok(()),
        }
    }

    /// Nobody works, leaves nor changes arms in a fight, or away with the surveyors.
    pub(crate) async fn check_here(&self, unit_ids: &[u64]) -> Result<(), String> {
        self.check_no_fight(unit_ids).await?;
        match who_surveys(&self.db_tables.pool, unit_ids).await.map_err(failed)? {
            Some(name) => Err(format!("{name} borne une terre : rappelez d'abord l'équipe")),
            None => Ok(()),
        }
    }

    /// The player says what someone does when nobody chooses for them.
    pub async fn set_stance(&self, player_id: u64, asked: SetStanceMsg) {
        let SetStanceMsg { unit_id, stance } = asked;
        if !self.db_tables.units.belongs_to(unit_id, player_id).await {
            return;
        }
        if let Err(e) = save_stance(&self.db_tables.pool, unit_id, stance).await {
            let reason = failed(e);
            return self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
        self.show_people(player_id, &[unit_id]).await;
    }
}
