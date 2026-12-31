//! What stress leaves in people: afflictions and virtues, and how afflictions heal.

use shared::people::{
    Causes, Home, Need, Stats, TraitRule, breaking, cure_days, mark_of_crisis, settings,
};
use shared::protocol::people::LifeEvent;
use sqlx::{PgConnection, Row};

use super::PopulationSystem;
use crate::database::tables::{Worker, give_traits, load_workers, remember};

/// The language of the messages.
const FRENCH: i16 = 1;

impl PopulationSystem {
    fn trait_name(&self, rule: &TraitRule) -> String {
        self.game_state
            .get_translation("trait", i32::from(rule.id), "name", FRENCH)
            .unwrap_or_else(|| rule.kind.slug().into())
    }

    /// Those who spent time in crisis since the last pass may break down. Gives what to tell the
    /// player. Call it once needs and stress are written.
    pub(super) async fn break_down(
        &self,
        db: &mut PgConnection,
        ids: &[i64],
    ) -> Result<Vec<String>, sqlx::Error> {
        let catalogue = &self.game_state.people;
        let speed = self.dev_config.speed_factor() as f64;
        let rows = sqlx::query(
            "SELECT d.unit_id, d.crisis_days, d.unhappy_days,
                    EXISTS (SELECT FROM units.life_events e WHERE e.unit_id = d.unit_id
                            AND e.kind = 'grief' AND e.at > now() - interval '1 day' * $3) AS grief,
                    (extract(epoch FROM now() - d.task_since) / 86400)::float8 AS task_days,
                    EXISTS (SELECT FROM units.unit_needs k JOIN units.needs n ON n.id = k.need_id
                            WHERE k.unit_id = d.unit_id AND n.slug IN ('food', 'warmth')
                              AND k.satisfaction < $2) AS hungry_or_cold
             FROM units.unit_derived_stats d WHERE d.unit_id = ANY($1) AND d.crisis_days > 0",
        )
        .bind(ids)
        .bind(settings::HUNGRY)
        .bind(settings::GRIEF_DAYS / speed)
        .fetch_all(&mut *db)
        .await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        sqlx::query("UPDATE units.unit_derived_stats SET crisis_days = 0 WHERE unit_id = ANY($1)")
            .bind(ids)
            .execute(&mut *db)
            .await?;
        let who: Vec<u64> = rows.iter().map(|row| row.get::<i64, _>("unit_id") as u64).collect();
        let people = load_workers(db, catalogue, &who).await?;

        let mut news = Vec::new();
        for row in &rows {
            let id = row.get::<i64, _>("unit_id") as u64;
            let Some(one) = people.iter().find(|one| one.id == id) else { continue };
            let stats: Stats = one.now();
            if rand::random::<f64>() >= breaking(&stats, row.get("crisis_days")) {
                continue;
            }
            let task_days: Option<f64> = row.get("task_days");
            let causes = Causes {
                hungry_or_cold: row.get("hungry_or_cold"),
                long_misery: row.get::<f64, _>("unhappy_days") >= settings::LEAVE_AFTER_DAYS,
                same_task: task_days.is_some_and(|days| days * speed >= settings::SAME_TASK_DAYS),
                grief: row.get("grief"),
            };
            let character = one.around.character;
            let Some(mark) = mark_of_crisis(&stats, character, causes, rand::random::<f64>) else {
                continue;
            };
            give_traits(db, id, &[mark]).await?;
            remember(db, id, LifeEvent::Crisis(mark)).await?;
            sqlx::query(
                "UPDATE units.unit_derived_stats SET stress = least(stress, $2) WHERE unit_id = $1",
            )
            .bind(id as i64)
            .bind(settings::AFTER_CRISIS)
            .execute(&mut *db)
            .await?;
            let Some(rule) = catalogue.trait_rule(mark) else { continue };
            let (name, mark) = (&one.name, self.trait_name(rule));
            news.push(match rule.cure {
                Some(need) => format!("{name} craque : {mark}. Cela se soigne par {}", by(need)),
                None => format!("{name} sort de sa crise avec plus de force : {mark}"),
            });
        }
        Ok(news)
    }

    /// Afflictions heal where there is a place for it, faster with someone skilled.
    pub(super) async fn heal(
        &self,
        db: &mut PgConnection,
        ids: &[i64],
        home: &Home,
        days: f64,
    ) -> Result<Vec<String>, sqlx::Error> {
        let catalogue = &self.game_state.people;
        let afflicted: Vec<(i64, i16)> = sqlx::query_as(
            "SELECT k.unit_id, k.trait_id FROM units.unit_traits k
             JOIN units.traits t ON t.id = k.trait_id
             WHERE k.unit_id = ANY($1) AND t.kind = 'affliction'",
        )
        .bind(ids)
        .fetch_all(&mut *db)
        .await?;
        if afflicted.is_empty() {
            return Ok(Vec::new());
        }
        let all: Vec<u64> = ids.iter().map(|&id| id as u64).collect();
        let people = load_workers(db, catalogue, &all).await?;

        let mut news = Vec::new();
        for (id, trait_id) in afflicted {
            let Some(rule) = catalogue.traits.iter().find(|rule| rule.id == trait_id) else {
                continue;
            };
            let Some((place, healer)) =
                rule.cure.map(|need| self.help(home, need, &people, id as u64))
            else {
                continue;
            };
            let Some(whole) = cure_days(place, healer) else { continue };
            let cured: f64 = sqlx::query_scalar(
                "UPDATE units.unit_traits SET cured = cured + $3
                 WHERE unit_id = $1 AND trait_id = $2 RETURNING cured",
            )
            .bind(id)
            .bind(trait_id)
            .bind(days / whole)
            .fetch_one(&mut *db)
            .await?;
            // Hours do not add up to exactly 1.
            if cured < 1.0 - 1e-9 {
                continue;
            }
            sqlx::query("DELETE FROM units.unit_traits WHERE unit_id = $1 AND trait_id = $2")
                .bind(id)
                .bind(trait_id)
                .execute(&mut *db)
                .await?;
            remember(db, id as u64, LifeEvent::Cured(rule.kind)).await?;
            if let Some(one) = people.iter().find(|one| one.id == id as u64) {
                news.push(format!("{} ne souffre plus : {}", one.name, self.trait_name(rule)));
            }
        }
        Ok(news)
    }

    /// The places of the domain for a cure, from 0, and the level of the best healer but the
    /// patient. No skill amuses people: there, the place alone makes the cure faster.
    fn help(&self, home: &Home, need: Need, people: &[Worker], patient: u64) -> (f64, f64) {
        let level = |slug: &str| {
            let Some(skill) = self.game_state.people.by_slug(slug) else { return 0.0 };
            let others = people.iter().filter(|one| one.id != patient);
            others.map(|one| one.level(skill.id)).fold(0.0, f64::max)
        };
        match need {
            Need::Faith => (home.faith, level("preaching")),
            Need::Care => (home.care, level("medicine")),
            Need::Leisure => (home.leisure, home.leisure.min(1.0) * settings::GREAT_HEALER),
            _ => (0.0, 0.0),
        }
    }
}

/// "la prière"…
fn by(need: Need) -> &'static str {
    match need {
        Need::Faith => "la prière",
        Need::Care => "la médecine",
        _ => "la distraction",
    }
}
