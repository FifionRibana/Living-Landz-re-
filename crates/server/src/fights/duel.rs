//! A duel of honour between two lords: the challenge, and what it leaves. It goes by turns, stops at
//! a fifth of the life and never kills.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use shared::combat::{Aftermath, Fight, Fighter, Severity, after_duel, lost_to_duel};
use shared::protocol::combat::{Duelist, Face, Stage};
use shared::protocol::people::LifeEvent;
use tokio::time::Instant;

use super::ending::End;
use super::{Against, Combatant, Fights, Saved, Session};
use crate::database::tables::{Place, close_fight, domain_of, hold, load_gear, load_stances, load_workers, travels};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::failed;

/// What a wound from a duel has in place of the species.
const CAUSE: &str = "duel";
/// What work the lords had begins again after so many seconds: longer than most duels.
const PAUSE: u64 = 600;

impl Fights {
    /// The lord of a player defies the one of another.
    pub async fn challenge(self: &Arc<Self>, player: u64, rival: u64) {
        match self.defy(player, rival).await {
            Ok(session) => {
                let fights = self.clone();
                tokio::spawn(async move { fights.wait_for_answer(session).await });
            }
            Err(reason) => self.people.bridge_sender.send(BridgeEvent::SendActionError { player_id: player, reason }),
        }
    }

    async fn defy(&self, player: u64, rival: u64) -> Result<Session, String> {
        if player == rival {
            return Err("Un seigneur ne se défie pas lui-même".into());
        }
        let saved = self.face_to_face(&[player, rival]).await?;
        let mut live = self.live.lock().await;
        if !live.here.contains(&rival) {
            return Err(format!("{} n'est pas là pour répondre", saved.people[1].name));
        }
        for (side, whose) in [player, rival].iter().enumerate() {
            if live.open.values().any(|open| open.players.len() > 1 && open.players.contains(whose)) {
                return Err(format!("{} a déjà un duel", saved.people[side].name));
            }
        }
        Ok(self.open(&mut live, saved))
    }

    /// The duel begins only if the other accepts in time, and if both are still there.
    async fn wait_for_answer(self: &Arc<Self>, mut session: Session) {
        let until = Instant::now() + self.clocks.challenge;
        let stage = |_: &Session, _, seconds| Stage::Challenge { by: 0, seconds };
        let done = |s: &Session| s.leaves || s.begins || s.here.contains(&false);
        self.listen(&mut session, until, self.clocks.slack, stage, done).await;
        let [one, other] = [0, 1].map(|side| session.saved.people[side].name.clone());
        let why = match &session {
            s if s.here.contains(&false) => Err("Le duel n'a pas lieu : l'un des deux est parti.".into()),
            s if s.leaves => Err(format!("Le duel entre {one} et {other} n'a pas lieu.")),
            s if !s.begins => Err(format!("{other} n'a pas répondu au défi de {one}.")),
            // They may have left, or changed arms, in the meantime.
            s => self.face_to_face(&s.saved.players).await,
        };
        match why {
            Ok(now) => session.saved = now,
            Err(reason) => return self.close(&session, Stage::Over { won: false, report: vec![reason] }).await,
        }
        let until = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs()) + PAUSE;
        if let Err(e) = self.begin(session, until).await {
            tracing::error!("A duel did not begin: {e}");
        }
    }

    /// The two lords, ready to fight, or why they cannot.
    async fn face_to_face(&self, players: &[u64]) -> Result<Saved, String> {
        let pool = self.pool();
        let (mut fighters, mut people, mut lords, mut cells) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for player in players {
            let lord = self.people.db_tables.units.load_lord_for_player(*player).await?;
            let lord = lord.ok_or("Aucun seigneur trouvé")?;
            self.people.check_no_fight(&[lord.id]).await?;
            let mut db = pool.acquire().await.map_err(failed)?;
            if travels(&mut db, lord.id).await.map_err(failed)? {
                return Err(format!("{} est en route", lord.first_name));
            }
            let id = [lord.id as i64];
            let workers = load_workers(&mut db, &self.people.game_state.people, &[lord.id]).await.map_err(failed)?;
            let worker = workers.first().ok_or("Aucun seigneur trouvé")?;
            let gear = load_gear(&mut db, &id).await.map_err(failed)?;
            let stance = load_stances(&mut db, &id).await.map_err(failed)?.first().map(|(_, stance)| *stance);
            let (fighter, combatant) = self.arm(worker, &gear, stance.unwrap_or_default(), true);
            lords.push(Duelist {
                face: Face { layers: lord.portrait_layers.clone(), avatar: lord.avatar_url.clone() },
                domain: domain_of(&mut db, lord.id).await.map_err(failed)?,
                arms: combatant.arms.clone(),
                vigor: fighter.stats.vigor,
                dexterity: fighter.stats.dexterity,
                perception: fighter.stats.perception,
            });
            if worker.pace() == 0.0 {
                return Err(format!("{} est trop blessé pour se battre", lord.first_name));
            }
            fighters.push(fighter);
            people.push(combatant);
            cells.push(lord.current_cell);
        }
        let pair: [Fighter; 2] = fighters.try_into().map_err(|_| "Un duel se fait à deux")?;
        if cells[0].to_hex().unsigned_distance_to(cells[1].to_hex()) > 1 {
            return Err(format!("{} est trop loin : il faut être sur la même case ou sur une case voisine", people[1].name));
        }
        let fight = Fight::duel(pair, i64::from(rand::random::<u32>()));
        if let Some(weak) = fight.fighters.iter().position(|one| !one.stands()) {
            return Err(format!("{} est trop blessé pour se battre", people[weak].name));
        }
        Ok(Saved { fight, players: players.into(), people, against: Against::Lords(lords), cell: cells[1], turns: true })
    }

    /// Writes it all at once, or nothing. Gives the side that won, and the report, the same for both.
    pub(super) async fn end_duel(&self, id: i64, session: &Session) -> Result<(Option<usize>, Vec<String>), String> {
        let Saved { fight, players, people, .. } = &session.saved;
        let actions = &self.people;
        let winner = match [0, 1].map(|side| fight.fighters[side].stands()) {
            [true, false] => Some(0),
            [false, true] => Some(1),
            // Neither could beat the other.
            _ => None,
        };
        let units: Vec<u64> = people.iter().map(|one| one.unit).collect();
        actions.feel(&units).await?;
        // Before the writes: each domain is read whole.
        let mut ends = Vec::new();
        for (side, who) in people.iter().enumerate() {
            let all = actions.db_tables.units.ids_of(players[side]).await?;
            let mut db = actions.db_tables.pool.acquire().await.map_err(failed)?;
            let everyone = load_workers(&mut db, &actions.game_state.people, &all).await.map_err(failed)?;
            let healer = self.healer_of(who.unit, &everyone, &units);
            let fighter = &fight.fighters[side];
            let mut after = after_duel(fighter, healer.is_some());
            let worker = everyone.into_iter().find(|one| one.id == who.unit);
            // A worse wound does not heal for a lighter one.
            let worse = worker.iter().filter_map(|one| one.wound.as_ref()).any(|wound| wound.severity > Severity::Light);
            if worse {
                after = Aftermath::Wounded(Severity::None, 0);
            }
            ends.push((End { who, fighter, after, healer, lost: lost_to_duel(fighter) }, worker));
        }

        let mut tx = actions.db_tables.pool.begin().await.map_err(failed)?;
        let mut places = units.clone();
        places.sort_unstable();
        let places: Vec<Place> = places.into_iter().map(Place::Person).collect();
        hold(&mut tx, &places).await.map_err(failed)?;
        let mut report = vec![headline(&people[0], &people[1], &fight.fighters, winner)];
        for (side, (end, worker)) in ends.iter().enumerate() {
            let (won, rival) = (winner == Some(side), people[1 - side].name.clone());
            let event = |wound| LifeEvent::Duel { rival: rival.clone(), won, wound };
            // It ends well for everyone if nobody won.
            let calm = won || winner.is_none();
            report.extend(self.mark(&mut tx, end, worker.as_ref(), CAUSE, calm, false, event).await?);
        }
        let outcomes: Vec<(u64, &str)> =
            ends.iter().enumerate().map(|(side, (end, _))| (end.who.unit, end.outcome(winner == Some(side)))).collect();
        close_fight(&mut tx, id, &outcomes, &report, [session.here[0], session.here[1]]).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        for (side, player) in players.iter().enumerate() {
            if session.here[side] {
                actions.show_people(*player, &[]).await;
            }
        }
        Ok((winner, report))
    }
}

fn headline(one: &Combatant, other: &Combatant, fighters: &[Fighter], winner: Option<usize>) -> String {
    let Some(winner) = winner else {
        return format!("{} et {} se sont battus en duel sans se départager.", one.name, other.name);
    };
    let (won, lost) = if winner == 0 { (one, other) } else { (other, one) };
    let how = match &fighters[1 - winner] {
        beaten if beaten.yielded => format!("{} s'est rendu", lost.name),
        beaten if beaten.fled => format!("{} a rompu le combat", lost.name),
        _ => format!("{} ne peut plus se battre", lost.name),
    };
    format!("{} a gagné son duel contre {} : {how}.", won.name, lost.name)
}
