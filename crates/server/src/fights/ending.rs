//! What a fight leaves: wounds, stress, wear, spoils, a line in the life of each, one report.

use shared::combat::{Aftermath, COMBAT, Fighter, Severity, aftermath};
use shared::protocol::people::LifeEvent;

use super::{Against, Combatant, Fights, Saved, Session};
use crate::database::tables::{
    Place, Worker, close_fight, hold, load_workers, remember, wear_out, wound,
};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::failed;

const MEDICINE: &str = "medicine";
/// The level of a companion.
const HEALER: f64 = 10.0;
const DAY: f64 = 86_400.0;
/// The spoils of beasts that nobody skinned with care.
const SPOILS_QUALITY: f64 = 50.0;

/// How one of them comes out of it.
pub(super) struct End<'a> {
    pub who: &'a Combatant,
    pub fighter: &'a Fighter,
    pub after: Aftermath,
    pub healer: Option<u64>,
    /// The part of their life that is gone for days.
    pub lost: f64,
}

impl End<'_> {
    fn is_dead(&self) -> bool {
        self.after == Aftermath::Dead
    }

    /// The new one: nothing for those who were hurt before, and not since.
    fn wound(&self) -> Option<(Severity, u32)> {
        match self.after {
            Aftermath::Wounded(severity, days) if severity != Severity::None && self.fighter.life < self.who.life => {
                Some((severity, days))
            }
            _ => None,
        }
    }

    pub(super) fn outcome(&self, won: bool) -> &'static str {
        match self.fighter {
            _ if self.is_dead() => "dead",
            one if one.is_down() => "down",
            one if one.fled => "fled",
            _ if won => "won",
            _ => "lost",
        }
    }
}

impl Fights {
    /// Writes it all at once, or nothing. Gives the side that won, and the report.
    pub(super) async fn end(&self, id: i64, session: &Session) -> Result<(Option<usize>, Vec<String>), String> {
        let Saved { fight, players, people, against, .. } = &session.saved;
        let Against::Beasts { species, foe, .. } = against else { return self.end_duel(id, session).await };
        let (player, here) = (&players[0], session.here[0]);
        let actions = &self.people;
        let (ours, beasts) = fight.fighters.split_at(people.len());
        let won = ours.iter().any(Fighter::stands) && !beasts.iter().any(Fighter::stands);
        let killed = beasts.iter().filter(|beast| beast.life <= 0).count() as u16;

        // Some may be gone for good in the meantime.
        let all = actions.db_tables.units.ids_of(*player).await?;
        let units: Vec<u64> = people.iter().map(|one| one.unit).filter(|id| all.contains(id)).collect();
        actions.feel(&units).await?;
        let mut db = actions.db_tables.pool.acquire().await.map_err(failed)?;
        let everyone = load_workers(&mut db, &actions.game_state.people, &all).await.map_err(failed)?;
        drop(db);
        let mut dice = fight.dice.clone();
        let fallen: Vec<u64> =
            people.iter().zip(ours).filter(|(_, one)| one.life <= 0).map(|(who, _)| who.unit).collect();
        let ends: Vec<End> = people
            .iter()
            .zip(ours)
            .filter(|(who, _)| units.contains(&who.unit))
            .map(|(who, fighter)| {
                let healer = self.healer_of(who.unit, &everyone, &fallen);
                let after = aftermath(fighter, healer.is_some(), who.lord, &mut dice);
                End { who, fighter, after, healer, lost: (1.0 - fighter.health()).clamp(0.0, 1.0) }
            })
            .collect();

        // Their work first: it still counts them.
        let in_bed = |end: &&End| end.is_dead() || end.wound().is_some_and(|(severity, _)| severity.rule().work == 0.0);
        let in_bed: Vec<u64> = ends.iter().filter(in_bed).map(|end| end.who.unit).collect();
        if !in_bed.is_empty() {
            actions.leave_work(&in_bed).await;
        }

        let lord = actions.find_lord_unit_id(*player).await?.ok_or("Aucun seigneur trouvé")?;
        let mut tx = actions.db_tables.pool.begin().await.map_err(failed)?;
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        let dead: Vec<u64> = ends.iter().filter(|end| end.is_dead()).map(|end| end.who.unit).collect();
        let mut report = vec![Self::headline(&session.saved, foe, won)];
        let count = beasts.len() as u16;
        for end in &ends {
            let worker = everyone.iter().find(|one| one.id == end.who.unit);
            let event = |wound| LifeEvent::Fight { foe: foe.clone(), count, won, wound };
            report.extend(self.mark(&mut tx, end, worker, foe, won, !dead.is_empty(), event).await?);
        }
        let mut stock_changed = false;
        for end in ends.iter().filter(|end| end.is_dead()) {
            let words = crate::population::bury_fallen(&mut tx, lord, end.who.unit).await.map_err(failed)?;
            report.extend(words.map(|words| format!("{words}.")));
            stock_changed = true;
        }
        if won && killed > 0 {
            let gains = actions.spoils(&mut tx, *species, killed, Place::Person(lord), SPOILS_QUALITY).await?;
            if !gains.is_empty() {
                report.push(format!("Butin : {}.", gains.join(", ")));
                stock_changed = true;
            }
        }
        let outcomes: Vec<(u64, &str)> = ends.iter().map(|end| (end.who.unit, end.outcome(won))).collect();
        close_fight(&mut tx, id, &outcomes, &report, [here, true]).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;

        let mut wilds = actions.wilds.lock().await;
        for _ in 0..killed {
            wilds.kill_near(&actions.game_state.species, *species, session.saved.cell);
        }
        drop(wilds);
        if here {
            if stock_changed {
                actions.show_stock(*player, lord).await;
            }
            if !dead.is_empty() {
                actions.bridge_sender.send(BridgeEvent::SendUnitsGone { player_id: *player, unit_ids: dead });
            }
            actions.show_people(*player, &[]).await;
        }
        Ok((won.then_some(0), report))
    }

    /// What it leaves to one of them: worn things, a wound, stress, a memory. Gives the line of the
    /// report, if any.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn mark(
        &self,
        db: &mut sqlx::PgConnection,
        end: &End<'_>,
        worker: Option<&Worker>,
        cause: &str,
        won: bool,
        companion_dead: bool,
        event: impl Fn(Severity) -> LifeEvent,
    ) -> Result<Option<String>, String> {
        self.wear(db, end).await.map_err(failed)?;
        if end.is_dead() {
            return Ok(None);
        }
        let mut line = None;
        let wounded = end.wound();
        if let Some((severity, days)) = wounded {
            let seconds = f64::from(days) * DAY / self.people.dev_config.speed_factor() as f64;
            wound(db, end.who.unit, severity, end.lost, cause, seconds, end.healer).await.map_err(failed)?;
            let name = severity.rule().name_fr.to_lowercase();
            line = Some(format!("{} : blessure {name}, {days} jours.", end.who.name));
        }
        let severity = wounded.map_or(Severity::None, |(severity, _)| severity);
        if let Some(one) = worker {
            let mut after = one.condition;
            after.shock(COMBAT.stress.of(won, severity, companion_dead), &one.now(), &one.around);
            sqlx::query("UPDATE units.unit_derived_stats SET stress = $2 WHERE unit_id = $1")
                .bind(one.id as i64)
                .bind(after.stress)
                .execute(&mut *db)
                .await
                .map_err(failed)?;
        }
        remember(db, end.who.unit, event(severity)).await.map_err(failed)?;
        Ok(line)
    }

    /// The best healer of the domain, if it has one, other than the patient and those who fell.
    pub(super) fn healer_of(&self, patient: u64, everyone: &[Worker], fallen: &[u64]) -> Option<u64> {
        let skill = self.people.game_state.people.skills.values().find(|skill| skill.slug == MEDICINE)?;
        let able = |one: &&Worker| {
            one.id != patient && !fallen.contains(&one.id) && one.pace() > 0.0 && one.knowledge(skill) >= HEALER
        };
        let best = everyone.iter().filter(able).max_by(|a, b| a.knowledge(skill).total_cmp(&b.knowledge(skill)))?;
        Some(best.id)
    }

    /// Blows given for the weapon, stopped for the shield, received for the armour, shared between
    /// its pieces.
    async fn wear(&self, db: &mut sqlx::PgConnection, end: &End<'_>) -> Result<(), sqlx::Error> {
        let (who, wear) = (end.who, end.fighter.wear);
        let each = f64::from(wear.armor) / who.armor.len().max(1) as f64;
        let used: Vec<(u64, f64)> = [(who.weapon, wear.weapon), (who.shield, wear.shield)]
            .into_iter()
            .filter_map(|(object, times)| Some((object?, f64::from(times))))
            .chain(who.armor.iter().map(|piece| (*piece, each)))
            .filter(|(_, times)| *times > 0.0)
            .collect();
        wear_out(db, &used).await
    }

    fn headline(saved: &Saved, foe: &str, won: bool) -> String {
        let Saved { fight, people, .. } = saved;
        let (ours, beasts) = fight.fighters.split_at(people.len());
        let names: Vec<&str> = people.iter().map(|one| one.name.as_str()).collect();
        let (who, many) = (names.join(" et "), names.len() > 1);
        let foe = COMBAT.foe(foe).map_or_else(String::new, |foe| foe.name_fr.to_lowercase());
        let foes = match beasts.len() {
            1 => format!("un {foe}"),
            2 => format!("deux {}", plural(&foe)),
            n => format!("{n} {}", plural(&foe)),
        };
        let fell = ours.iter().all(|one| one.life <= 0);
        let (one, several) = match won {
            true if beasts.iter().any(|one| one.life <= 0) => ("a vaincu", "ont vaincu"),
            true => ("a mis en fuite", "ont mis en fuite"),
            false if fell => ("s'est fait terrasser par", "se sont fait terrasser par"),
            false => ("a reculé devant", "ont reculé devant"),
        };
        format!("{who} {} {foes}.", if many { several } else { one })
    }
}

/// « ours » stays as it is.
fn plural(foe: &str) -> String {
    if foe.ends_with('s') { foe.into() } else { format!("{foe}s") }
}
