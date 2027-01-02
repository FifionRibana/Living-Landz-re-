//! The groups: how a player makes them, and how they come to a battle with their real people.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use shared::combat::{COMBAT, Fighter, Group, GroupKind, Officer, Person, Posture};
use shared::grid::GridCell;
use shared::people::settings::ADULT_AGE;
use shared::protocol::combat::{CALL_REACH, Face, SetTroopMsg, TroopsMsg};

use super::{Combatant, Fights};
use crate::action_processor::ActionProcessor;
use crate::database::tables::{
    Gear, Worker, load_gear, load_stances, load_troops, load_workers, save_troop, standing_at,
};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::failed;

/// More groups than this could not be led in the time of a turn.
const MOST_BANDS: usize = 6;
/// Groups begin this far from their enemies, as in the reference, if there is room.
const APART: i32 = 3;
/// No group looks for a place further than this.
const PLACE_REACH: i32 = 8;
const COMMAND: &str = "command";
const SPEAR: &str = "spear";

/// The people of a group in a battle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Band {
    pub name: String,
    pub face: Option<Face>,
    /// What it does when nobody chooses: the posture of its officer.
    pub posture: Posture,
    pub officer: Option<u64>,
    /// Nobody of ours for raiders.
    pub members: Vec<Combatant>,
}

/// A lord and the groups that hear them.
pub(super) struct Army {
    pub player: u64,
    pub name: String,
    pub lord: Combatant,
    /// Well enough to fight beside a group.
    pub able: bool,
    pub cell: GridCell,
    pub bands: Vec<(Band, Group)>,
}

impl Fights {
    /// The groups of a player that stand near their lord, ready to fight, or why there is none.
    pub(super) async fn army(&self, player: u64, side: u8) -> Result<Army, String> {
        let (people, game) = (&self.people, &self.people.game_state);
        let lord = people.db_tables.units.load_lord_for_player(player).await?.ok_or("Aucun seigneur trouvé")?;
        people.check_no_fight(&[lord.id]).await?;
        let domain = people.db_tables.units.ids_of(player).await?;
        let troops = load_troops(self.pool(), player, &domain).await.map_err(failed)?;
        let mut all: Vec<u64> = troops.iter().flat_map(|troop| troop.members.iter().copied()).collect();
        all.push(lord.id);

        let mut db = self.pool().acquire().await.map_err(failed)?;
        let mut at = standing_at(&mut db, &all).await.map_err(failed)?;
        let Some(cell) = at.get(&lord.id).copied() else { return Err(format!("{} est en route", lord.first_name)) };
        at.retain(|_, place| steps(*place, cell) <= CALL_REACH);
        let near: Vec<u64> = all.into_iter().filter(|id| at.contains_key(id)).collect();
        let ids: Vec<i64> = near.iter().map(|id| *id as i64).collect();
        let workers = load_workers(&mut db, &game.people, &near).await.map_err(failed)?;
        let gear = load_gear(&mut db, &ids).await.map_err(failed)?;
        let stances: HashMap<_, _> = load_stances(&mut db, &ids).await.map_err(failed)?.into_iter().collect();
        drop(db);

        let arm = |one: &Worker| {
            let gear: Vec<Gear> = gear.iter().filter(|gear| gear.unit_id == one.id as i64).copied().collect();
            self.arm(one, &gear, stances.get(&one.id).copied().unwrap_or_default(), one.id == lord.id)
        };
        let worker = |id: u64| workers.iter().find(|one| one.id == id);
        let mut bands = Vec::new();
        for troop in &troops {
            let ready = |one: &&Worker| one.age >= ADULT_AGE && one.pace() > 0.0 && one.id != lord.id;
            let there: Vec<&Worker> = troop.members.iter().filter_map(|id| worker(*id)).filter(ready).collect();
            let Some(first) = there.first() else { continue };
            let officer = there.iter().find(|one| Some(one.id) == troop.officer);
            let (fighters, members): (Vec<Fighter>, Vec<Combatant>) = there.iter().map(|one| arm(one)).unzip();
            let Some(body) = Fighter::mean(&fighters) else { continue };
            let armed = |slug: &str| {
                let name = COMBAT.weapon(slug).map(|weapon| weapon.name_fr.to_lowercase());
                members.iter().filter(|one| Some(&one.arms) == name.as_ref()).count() * 2 > members.len()
            };
            let kind = match &body {
                body if body.ranged => GroupKind::Archers,
                _ if armed(SPEAR) => GroupKind::Spears,
                _ => GroupKind::Infantry,
            };
            let command = game.people.skills.values().find(|skill| skill.slug == COMMAND);
            let leads = officer.map(|one| Officer {
                presence: one.now().presence.into(),
                command: command.map_or(0.0, |skill| one.knowledge(skill)),
            });
            let face = match officer {
                Some(one) => {
                    let unit = people.db_tables.units.load_unit(one.id).await?;
                    Some(Face { layers: unit.portrait_layers.clone(), avatar: unit.avatar_url.clone() })
                }
                None => None,
            };
            let given = |one: &Worker| one.name.split(' ').next().unwrap_or_default().to_string();
            let band = Band {
                name: officer.map_or_else(|| format!("la bande de {}", given(first)), |one| given(one)),
                face,
                posture: officer.and_then(|one| stances.get(&one.id)).copied().unwrap_or_default().posture,
                officer: officer.map(|one| one.id),
                members,
            };
            let count = there.len() as u32;
            let mut places: HashMap<GridCell, usize> = HashMap::new();
            for one in &there {
                *places.entry(at[&one.id]).or_default() += 1;
            }
            let most = places.into_iter().max_by_key(|(cell, count)| (*count, cell.q, cell.r));
            let place = officer.map(|one| at[&one.id]).or(most.map(|(cell, _)| cell)).unwrap_or(cell);
            bands.push((band, Group::new(side, kind, body, count, place, leads)));
        }
        bands.sort_by_key(|(_, group)| std::cmp::Reverse(group.count));
        bands.truncate(MOST_BANDS);
        if bands.is_empty() {
            return Err(format!("{} n'a aucun groupe prêt à moins de {CALL_REACH} cases", lord.first_name));
        }
        let ours = worker(lord.id).ok_or("Aucun seigneur trouvé")?;
        Ok(Army { player, name: lord.first_name.clone(), able: ours.pace() > 0.0, lord: arm(ours).1, cell, bands })
    }
}

/// Raiders who come on a cell: a chief leads each group.
pub(super) fn raiders(count: u32, at: GridCell) -> Vec<(Band, Group)> {
    let (Some(bandit), Some(chief)) = (COMBAT.foe("bandit"), COMBAT.foe("banditChief")) else { return Vec::new() };
    let foot = Fighter::foe(bandit, 1, 50.0);
    let bow = Fighter::person(&Person {
        side: 1,
        stats: foot.stats,
        level: bandit.level,
        ranged_level: bandit.level,
        weapon: COMBAT.weapon("woodenBow").unwrap(),
        quality: 50.0,
        armor: COMBAT.armor("none").unwrap(),
        shield: false,
        posture: Posture::Aggressive,
        habit: None,
    });
    let officer = Officer { presence: chief.stats[5].into(), command: chief.level };
    // As on the first screen: 34 on foot, 14 archers, 24 on foot.
    let archers = count / 5;
    let second = if count >= 24 { count / 3 } else { 0 };
    let band = |name: &str, kind, body: &Fighter, count| {
        let band = Band { name: name.into(), face: None, posture: Posture::Aggressive, officer: None, members: Vec::new() };
        (band, Group::new(1, kind, body.clone(), count, at, Some(officer)))
    };
    let all = [
        band("la bande de pillards", GroupKind::Infantry, &foot, count - archers - second),
        band("la bande d'archers", GroupKind::Archers, &bow, archers),
        band("la bande de rôdeurs", GroupKind::Infantry, &foot, second),
    ];
    all.into_iter().filter(|(_, group)| group.count > 0).collect()
}

/// Puts each group on a cell of its own: the nearest free one to where its people are, and far
/// enough from the enemies who have theirs.
pub(super) fn settle(groups: &mut [Group], ground: &HashMap<GridCell, String>) -> Result<(), String> {
    let blocked = |cell: &GridCell| ground.get(cell).and_then(|slug| COMBAT.cover(slug)).is_some_and(|one| one.blocked);
    for i in 0..groups.len() {
        let (placed, rest) = groups.split_at_mut(i);
        let group = &mut rest[0];
        let wanted = group.heart();
        let side = group.side;
        let gap = |cell: GridCell| {
            let enemies = placed.iter().filter(|other| other.side != side);
            enemies.map(|other| steps(other.heart(), cell)).min().unwrap_or(APART).min(APART)
        };
        let around = wanted.to_hex().range(PLACE_REACH as u32).map(|hex| GridCell::from_hex(&hex));
        let free = around.filter(|cell| !blocked(cell) && !placed.iter().any(|other| other.heart() == *cell));
        // A cell between two groups of a side, for those who spread and to read them on the map.
        let crowd = |cell: GridCell| placed.iter().filter(|other| steps(other.heart(), cell) < 2).count();
        // Far from the enemy first, then near their people.
        let best = free.min_by_key(|cell| (-gap(*cell), crowd(*cell), steps(*cell, wanted), cell.q, cell.r));
        group.cells = vec![best.ok_or("Il n'y a pas la place de se battre ici")?];
    }
    Ok(())
}

pub(super) fn steps(a: GridCell, b: GridCell) -> i32 {
    a.to_hex().unsigned_distance_to(b.to_hex()) as i32
}

impl ActionProcessor {
    pub async fn show_troops(&self, player_id: u64) {
        let read = async {
            let domain = self.db_tables.units.ids_of(player_id).await?;
            load_troops(&self.db_tables.pool, player_id, &domain).await.map_err(failed)
        };
        match read.await {
            Ok(troops) => self.bridge_sender.send(BridgeEvent::SendTroops { player_id, troops: TroopsMsg(troops) }),
            Err(e) => tracing::error!("The groups of player {player_id} are not shown: {e}"),
        }
    }

    /// The player makes a group of these people, changes one or ends it.
    pub async fn set_troop(&self, player_id: u64, asked: SetTroopMsg) {
        if let Err(reason) = self.try_set_troop(player_id, &asked).await {
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
        self.show_troops(player_id).await;
    }

    async fn try_set_troop(&self, player: u64, asked: &SetTroopMsg) -> Result<(), String> {
        let domain = self.db_tables.units.ids_of(player).await?;
        let lord = self.find_lord_unit_id(player).await?;
        if asked.members.iter().any(|one| !domain.contains(one) || Some(*one) == lord) {
            return Err("Un groupe se forme avec les gens de son domaine".into());
        }
        let now = load_troops(&self.db_tables.pool, player, &domain).await.map_err(failed)?;
        let before = now.iter().filter(|troop| Some(troop.id) == asked.id).flat_map(|troop| &troop.members);
        let concerned: Vec<u64> = asked.members.iter().chain(before).copied().collect();
        self.check_no_fight(&concerned).await?;
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let workers = load_workers(&mut db, &self.game_state.people, &asked.members).await.map_err(failed)?;
        drop(db);
        if let Some(child) = workers.iter().find(|one| one.age < ADULT_AGE) {
            return Err(format!("{} est trop jeune pour se battre", child.name));
        }
        let officer = asked.officer.filter(|one| asked.members.contains(one));
        save_troop(&self.db_tables.pool, player, asked.id, officer, &asked.members).await.map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_has_a_dry_cell_of_their_own_away_from_the_enemy() {
        let here = GridCell { q: 0, r: 0 };
        let water = HashMap::from([(here, "water".to_string()), (GridCell { q: 1, r: 0 }, "water".to_string())]);
        let all: Vec<Group> = raiders(40, here).into_iter().map(|(_, group)| group).collect();
        let mut groups: Vec<Group> = all.iter().cloned().map(|group| Group { side: 0, ..group }).chain(all.clone()).collect();
        assert_eq!(all.iter().map(|group| group.count).sum::<u32>(), 40);
        settle(&mut groups, &water).unwrap();
        for (i, one) in groups.iter().enumerate() {
            assert!(!water.contains_key(&one.heart()));
            for other in &groups[..i] {
                let far = steps(one.heart(), other.heart());
                assert!(far >= if one.side == other.side { 2 } else { APART }, "{far}");
            }
        }
    }
}
