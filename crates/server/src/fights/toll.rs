//! What a battle leaves: the dead, the wounded and those who ran, drawn among the real people of
//! each group. All of it is written at once, or nothing.

use shared::combat::{Aftermath, Battle, Dice, Fighter, GroupWhat, Reaction, Severity, aftermath, toll};
use shared::protocol::people::LifeEvent;

use super::battle::{Clash, SavedBattle};
use super::ending::End;
use super::{Combatant, Fights};
use crate::database::tables::{Place, close_fight, hold, load_workers};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::failed;

const CAUSE: &str = "battle";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fate {
    Dead,
    Wounded,
    /// Ran away, and comes back.
    Scattered,
    Unhurt,
}

/// What became of the members of each group of a side, in their order.
fn fates(saved: &SavedBattle, side: u8, dice: &mut Dice) -> Vec<(usize, usize, Fate)> {
    let SavedBattle { battle, bands, .. } = saved;
    let (mut fallen, mut missing, mut all) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (band, group)) in bands.iter().zip(&battle.groups).enumerate().filter(|(_, (_, group))| group.side == side) {
        let fell = battle.log.iter().any(|event| event.what == GroupWhat::Officer && event.on == Some(i));
        let officer = band.members.iter().position(|one| fell && Some(one.unit) == band.officer);
        let mut others: Vec<(f64, usize)> =
            (0..band.members.len()).filter(|k| Some(*k) != officer).map(|k| (dice.roll(), k)).collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        let lost = (group.first.saturating_sub(group.count) as usize).saturating_sub(officer.iter().count());
        fallen.extend(officer.map(|k| (i, k)));
        missing.extend(others.iter().take(lost).map(|(roll, k)| (*roll, i, *k)));
        all.extend((0..band.members.len()).map(|k| (i, k)));
    }
    // In any order, or the first group would have all the dead.
    for one in &mut missing {
        one.0 = dice.roll();
    }
    missing.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [dead, wounded, _] = toll((fallen.len() + missing.len()) as u32).map(|count| count as usize);
    let wounded = wounded.saturating_sub(fallen.len());
    let fate = |(i, k): (usize, usize)| {
        if fallen.contains(&(i, k)) {
            return Fate::Wounded;
        }
        match missing.iter().position(|one| (one.1, one.2) == (i, k)) {
            Some(rank) if rank < dead => Fate::Dead,
            Some(rank) if rank < dead + wounded => Fate::Wounded,
            Some(_) => Fate::Scattered,
            None => Fate::Unhurt,
        }
    };
    all.into_iter().map(|(i, k)| (i, k, fate((i, k)))).collect()
}

/// Someone of a group after the battle: the mean of all, worn by the blows of the group.
fn fighter_after(battle: &Battle, i: usize) -> Fighter {
    let mut one = battle.groups[i].body.clone();
    one.wear = Default::default();
    for event in &battle.log {
        let (by, on) = (event.by == Some(i), event.on == Some(i));
        match event.what {
            GroupWhat::Hit { .. } | GroupWhat::Ambush { .. } if by => one.wear.weapon += 1,
            GroupWhat::Hit { reaction: Reaction::Parry, success: true, .. } if on => one.wear.shield += 1,
            // The one who is struck gives the blow back.
            GroupWhat::Return { .. } if on => one.wear.weapon += 1,
            GroupWhat::Return { .. } if by => one.wear.armor += 1,
            GroupWhat::Hit { .. } | GroupWhat::Ambush { .. } if on => one.wear.armor += 1,
            _ => {}
        }
    }
    one
}

/// As much life as a wound of this kind leaves.
fn wounded_to(one: &mut Fighter, severity: Severity) {
    one.life = (f64::from(one.max_life) * (1.0 - severity.rule().lost_from)).floor() as i32;
}

impl Fights {
    /// Gives the side that won, and the report, the same for both.
    pub(super) async fn end_battle(&self, id: i64, clash: &Clash) -> Result<(Option<usize>, Vec<String>), String> {
        let (saved, actions) = (&clash.saved, &self.people);
        let SavedBattle { battle, players, sides, lords, bands, .. } = saved;
        let winner = match [battle.holds(0), battle.holds(1)] {
            [true, false] => Some(0),
            [false, true] => Some(1),
            _ => None,
        };
        let mut dice = battle.dice().clone();
        let mut report = vec![headline(sides, winner)];
        let (mut ends, mut readers) = (Vec::new(), Vec::new());
        for (side, player) in players.iter().enumerate() {
            let all = actions.db_tables.units.ids_of(*player).await?;
            let fates = fates(saved, side as u8, &mut dice);
            let fallen: Vec<u64> = fates
                .iter()
                .filter(|(.., fate)| matches!(fate, Fate::Dead | Fate::Wounded))
                .map(|(i, k, _)| bands[*i].members[*k].unit)
                .chain(saved.lord_fell(side).then_some(lords[side].0.unit))
                .collect();
            report.push(losses(saved, side, &fates));
            let members = fates.into_iter().map(|(i, k, fate)| (bands[i].members[k].clone(), Some(i), fate));
            let lord = if saved.lord_fell(side) { Fate::Wounded } else { Fate::Unhurt };
            let people: Vec<(Combatant, Option<usize>, Fate)> =
                members.chain([(lords[side].0.clone(), None, lord)]).filter(|(one, ..)| all.contains(&one.unit)).collect();
            actions.feel(&people.iter().map(|(one, ..)| one.unit).collect::<Vec<_>>()).await?;
            let mut db = actions.db_tables.pool.acquire().await.map_err(failed)?;
            let everyone = load_workers(&mut db, &actions.game_state.people, &all).await.map_err(failed)?;
            drop(db);
            for (mut who, group, fate) in people {
                // A lord who fights wears nothing: the blows are those of the group.
                let mut fighter = match group {
                    Some(i) => fighter_after(battle, i),
                    None => Fighter { wear: Default::default(), ..battle.groups[0].body.clone() },
                };
                fighter.life = fighter.max_life;
                // Hurt or not before, a wound of a battle counts.
                who.life = i32::MAX;
                let healer = self.healer_of(who.unit, &everyone, &fallen);
                let worker = everyone.iter().find(|one| one.id == who.unit).cloned();
                // A worse wound does not heal for a lighter one.
                let worse = worker.iter().filter_map(|one| one.wound.as_ref()).any(|one| one.severity > Severity::Medium);
                let after = match fate {
                    Fate::Dead => Aftermath::Dead,
                    Fate::Wounded if !worse => {
                        wounded_to(&mut fighter, Severity::Medium);
                        aftermath(&fighter, healer.is_some(), true, &mut dice)
                    }
                    _ => Aftermath::Wounded(Severity::None, 0),
                };
                let outcome = match fate {
                    Fate::Dead => "dead",
                    Fate::Wounded => "down",
                    Fate::Scattered => "fled",
                    Fate::Unhurt if group.is_some_and(|i| battle.groups[i].routs) => "fled",
                    Fate::Unhurt if winner == Some(side) => "won",
                    Fate::Unhurt => "lost",
                };
                ends.push((side, who, fighter, after, healer, outcome, worker));
            }
            let lord = actions.find_lord_unit_id(*player).await?.ok_or("Aucun seigneur trouvé")?;
            readers.push((*player, lord));
        }

        if players.len() == 1 {
            let raiders = battle.groups.iter().filter(|group| group.side == 1);
            let missing: u32 = raiders.map(|group| group.first.saturating_sub(group.count)).sum();
            report.push(format!("{} : {missing} hors de combat.", sides[1]));
        }

        // Their work first: it still counts them.
        let dead = |side: usize| {
            let dead = ends.iter().filter(move |end| end.0 == side && end.3 == Aftermath::Dead);
            dead.map(|end| end.1.unit).collect::<Vec<u64>>()
        };
        let dead: Vec<Vec<u64>> = (0..players.len()).map(dead).collect();
        if !dead.concat().is_empty() {
            actions.leave_work(&dead.concat()).await;
        }
        let mut tx = actions.db_tables.pool.begin().await.map_err(failed)?;
        let mut places: Vec<u64> = readers.iter().map(|(_, lord)| *lord).collect();
        places.sort_unstable();
        hold(&mut tx, &places.into_iter().map(Place::Person).collect::<Vec<_>>()).await.map_err(failed)?;
        for (side, who, fighter, after, healer, _, worker) in &ends {
            let (won, against) = (winner == Some(*side), &sides[1 - side]);
            let event = |wound| LifeEvent::Battle { against: against.clone(), won, wound };
            let lost = (1.0 - fighter.health()).clamp(0.0, 1.0);
            let end = End { who, fighter, after: *after, healer: *healer, lost };
            // It ends well for everyone if nobody won.
            let calm = won || winner.is_none();
            self.mark(&mut tx, &end, worker.as_ref(), CAUSE, calm, !dead[*side].is_empty(), event).await?;
        }
        for (side, dead) in dead.iter().enumerate() {
            for unit in dead {
                crate::population::bury_fallen(&mut tx, readers[side].1, *unit).await.map_err(failed)?;
            }
        }
        let outcomes: Vec<(u64, &str)> = ends.iter().map(|end| (end.1.unit, end.5)).collect();
        let told = [clash.here[0], clash.here.get(1).copied().unwrap_or(true)];
        close_fight(&mut tx, id, &outcomes, &report, told).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;

        for (side, (player_id, lord)) in readers.into_iter().enumerate().filter(|(side, _)| clash.here[*side]) {
            if !dead[side].is_empty() {
                let unit_ids = dead[side].clone();
                actions.bridge_sender.send(BridgeEvent::SendUnitsGone { player_id, unit_ids });
                // The arms of the dead come back to their lord.
                actions.show_stock(player_id, lord).await;
            }
            actions.show_people(player_id, &[]).await;
            actions.show_troops(player_id).await;
        }
        Ok((winner, report))
    }
}

fn headline(sides: &[String; 2], winner: Option<usize>) -> String {
    let Some(winner) = winner else {
        return format!("{} et {} se sont battus sans se départager : chacun garde le terrain qu'il tient.", sides[0], sides[1]);
    };
    let beaten = &sides[1 - winner];
    let beaten = beaten.strip_prefix("Les ").map_or_else(|| beaten.clone(), |them| format!("les {them}"));
    format!("{} : bataille gagnée contre {beaten}.", sides[winner])
}

/// « Aldric : 2 morts (Odon, Jehan), 1 blessé (Mahaut), aucun dispersé. »
fn losses(saved: &SavedBattle, side: usize, fates: &[(usize, usize, Fate)]) -> String {
    let of = |wanted: Fate| -> Vec<&str> {
        let those = fates.iter().filter(move |(.., fate)| *fate == wanted);
        those.map(|(i, k, _)| saved.bands[*i].members[*k].name.as_str()).collect()
    };
    let say = |names: Vec<&str>, one: &str| match names.len() {
        0 => format!("aucun {one}"),
        1 => format!("1 {one} ({})", names[0]),
        count => format!("{count} {one}s ({})", names.join(", ")),
    };
    let all = [say(of(Fate::Dead), "mort"), say(of(Fate::Wounded), "blessé"), say(of(Fate::Scattered), "dispersé")];
    let lord = if saved.lord_fell(side) { " Blessure moyenne pour le seigneur." } else { "" };
    format!("{} : {}.{lord}", saved.sides[side], all.join(", "))
}

#[cfg(test)]
mod tests {
    use shared::combat::COMBAT;

    use super::*;

    #[test]
    fn a_wound_of_a_battle_is_a_medium_one() {
        let mut one = Fighter::foe(COMBAT.foe("bandit").unwrap(), 0, 50.0);
        wounded_to(&mut one, Severity::Medium);
        let after = aftermath(&one, false, true, &mut Dice::new(1));
        assert!(matches!(after, Aftermath::Wounded(Severity::Medium, 10)), "{after:?}");
    }
}
