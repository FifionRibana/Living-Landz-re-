//! Who fights, and with what.

use shared::EquipmentSlotEnum;
use shared::combat::{COMBAT, Fight, Fighter, Person};
use shared::protocol::combat::Stance;

use super::{Against, Combatant, Fights, Saved};
use crate::database::tables::{Gear, Worker, load_gear, load_stances, load_workers, outsiders};
use crate::wildlife::Deed;
use crate::work::failed;

/// What any other tool in hand is worth.
const ANY_TOOL: &str = "club";

impl Fights {
    /// The fight that an encounter begins, or nothing when they are all gone. One beast for each
    /// person: the rest of the pack looks on.
    pub(super) async fn muster(&self, deed: &Deed) -> Result<Option<Saved>, String> {
        let Deed::Met { species, player, people, until, cell, distance, pack, .. } = deed else { return Ok(None) };
        let pool = self.pool();
        let game = &self.people.game_state;
        let slug = game.species.iter().find(|one| one.id == *species).map(|one| one.slug.as_str());
        let Some(foe) = slug.and_then(|slug| COMBAT.foe(slug)) else { return Ok(None) };

        let still = outsiders(pool).await.map_err(failed)?;
        let still = |id: &u64| still.iter().any(|one| one.id == *id && one.cell == *cell);
        let there: Vec<u64> = people.iter().copied().filter(still).collect();
        let Some(lord) = self.people.find_lord_unit_id(*player).await? else { return Ok(None) };
        if there.is_empty() {
            return Ok(None);
        }
        let mut db = pool.acquire().await.map_err(failed)?;
        let workers = load_workers(&mut db, &game.people, &there).await.map_err(failed)?;
        let ids: Vec<i64> = there.iter().map(|id| *id as i64).collect();
        let gear = load_gear(&mut db, &ids).await.map_err(failed)?;
        let stances = load_stances(&mut db, &ids).await.map_err(failed)?;
        drop(db);

        let (mut fighters, mut people) = (Vec::new(), Vec::new());
        for one in &workers {
            let gear: Vec<Gear> = gear.iter().filter(|gear| gear.unit_id == one.id as i64).copied().collect();
            let stance = stances.iter().find(|(id, _)| *id == one.id).map(|(_, stance)| *stance).unwrap_or_default();
            let (fighter, combatant) = self.arm(one, &gear, stance, one.id == lord);
            fighters.push(fighter);
            people.push(combatant);
        }
        if let [one, other] = &mut fighters[..] {
            (one.protects, other.protects) = (Some(1), Some(0));
        }
        let beasts = people.len().min((*pack).into());
        fighters.extend((0..beasts).map(|_| Fighter::foe(foe, 1, 50.0)));
        // Within what the client of a database and JSON both keep whole.
        let seed = i64::from(rand::random::<u32>());
        Ok(Some(Saved {
            fight: Fight::new(fighters, seed, *distance),
            players: vec![*player],
            people,
            against: Against::Beasts { species: *species, foe: foe.slug.clone(), until: *until },
            cell: *cell,
            turns: false,
        }))
    }

    pub(super) fn arm(&self, one: &Worker, gear: &[Gear], stance: Stance, lord: bool) -> (Fighter, Combatant) {
        let level = |slug: &str| {
            let skill = self.people.game_state.people.skills.values().find(|skill| skill.slug == slug);
            skill.map_or(0.0, |skill| one.knowledge(skill))
        };
        // What is broken no longer serves.
        let sound = || gear.iter().filter(|gear| gear.condition > 0.0);
        let in_hand = sound().find(|gear| gear.slot == EquipmentSlotEnum::MainHand.to_id());
        let weapon = in_hand.and_then(|gear| COMBAT.weapon_of(gear.item).or(COMBAT.weapon(ANY_TOOL)));
        let shield = sound().find(|gear| gear.is_shield());
        let worn: Vec<&Gear> = sound().filter(|gear| COMBAT.armor_of(&[gear.item]).armor > 0.0).collect();
        let weapon = weapon.unwrap_or(COMBAT.weapon("fists").unwrap());
        let mut fighter = Fighter::person(&Person {
            side: 0,
            stats: one.now(),
            level: level("meleeCombat"),
            ranged_level: level("rangedCombat"),
            weapon,
            quality: in_hand.map_or(50.0, |gear| gear.quality.into()),
            armor: &COMBAT.armor_of(&worn.iter().map(|gear| gear.item).collect::<Vec<_>>()),
            shield: shield.is_some(),
            posture: stance.posture,
            habit: stance.reaction,
        });
        let lost = one.wound.as_ref().map_or(0.0, |wound| wound.lost);
        fighter.life = (f64::from(fighter.max_life) * (1.0 - lost)).round().max(1.0) as i32;
        let id = |gear: &Gear| gear.id as u64;
        let combatant = Combatant {
            unit: one.id,
            name: one.name.split(' ').next().unwrap_or_default().into(),
            lord,
            arms: weapon.name_fr.to_lowercase() + if shield.is_some() { " et bouclier" } else { "" },
            life: fighter.life,
            // A tool wears by the hour, not by the blow.
            weapon: in_hand.filter(|gear| gear.is_weapon).map(id),
            shield: shield.map(id),
            armor: worn.into_iter().map(id).collect(),
        };
        (fighter, combatant)
    }
}

