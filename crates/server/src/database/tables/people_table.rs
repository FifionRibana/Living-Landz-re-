//! What people can do: statistics, hours of practice, trades, masters.

use shared::ProfessionEnum;
use shared::people::{
    Catalogue, Hours, Learner, Master, Skill, Stats, forget, kept_alive, knowledge, learn, level,
    settings, with_basics,
};
use sqlx::{PgConnection, Row};

/// Someone at work, as they are now.
#[derive(Debug, Clone)]
pub struct Worker {
    pub id: u64,
    pub name: String,
    pub profession: ProfessionEnum,
    pub age: f64,
    pub birth: Stats,
    /// What is left of their hours once oblivion has passed.
    pub known: Hours,
    /// Whether someone learns from them at the moment.
    pub teaches: bool,
}

impl Worker {
    /// The level that counts at work.
    pub fn knowledge(&self, skill: &Skill) -> f64 {
        knowledge(&self.known, skill, &self.birth, self.age)
    }

    /// The level of their own practice, for teaching.
    pub fn level(&self, skill: i16) -> f64 {
        level(self.known.get(&skill).copied().unwrap_or(0.0))
    }
}

pub async fn load_workers(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    ids: &[u64],
) -> Result<Vec<Worker>, sqlx::Error> {
    let ids: Vec<i64> = ids.iter().map(|&id| id as i64).collect();
    let rows = sqlx::query(
        "SELECT u.id, u.first_name || ' ' || u.last_name AS name, u.profession_id,
                s.vigor, s.dexterity, s.perception, s.mind, s.will, s.presence,
                (extract(epoch FROM now() - u.born_at) / 86400)::float8 AS days,
                EXISTS (SELECT FROM units.mentorships m
                        WHERE m.master_id = u.id AND m.ended_at IS NULL) AS teaches
         FROM units.units u JOIN units.unit_base_stats s ON s.unit_id = u.id
         WHERE u.id = ANY($1) ORDER BY u.id",
    )
    .bind(&ids)
    .fetch_all(&mut *db)
    .await?;
    let mut workers: Vec<Worker> = rows
        .iter()
        .map(|row| Worker {
            id: row.get::<i64, _>("id") as u64,
            name: row.get("name"),
            profession: ProfessionEnum::from_id(row.get("profession_id"))
                .unwrap_or(ProfessionEnum::Unknown),
            age: row.get::<f64, _>("days") / settings::DAYS_PER_YEAR,
            birth: Stats {
                vigor: row.get("vigor"),
                dexterity: row.get("dexterity"),
                perception: row.get("perception"),
                mind: row.get("mind"),
                will: row.get("will"),
                presence: row.get("presence"),
            },
            known: Hours::new(),
            teaches: row.get("teaches"),
        })
        .collect();

    // `updated_at` says up to when oblivion was already counted.
    let practice: Vec<(i64, i16, f64, f64, f64, f64)> = sqlx::query_as(
        "SELECT k.unit_id, k.skill_id, k.hours, k.best_hours,
                (extract(epoch FROM now() - k.last_practiced_at) / 86400)::float8,
                (extract(epoch FROM now() - k.updated_at) / 86400)::float8
         FROM units.unit_skills k WHERE k.unit_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *db)
    .await?;
    for (unit, skill, hours, best, idle, apply) in practice {
        if let Some(worker) = workers.iter_mut().find(|worker| worker.id == unit as u64) {
            worker.known.insert(skill, forget(hours, best, idle, apply));
        }
    }
    for worker in &mut workers {
        with_basics(catalogue, &mut worker.known);
    }
    Ok(workers)
}

/// Give someone hours of practice in a skill, and write what it changes.
pub async fn practise(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    worker: &mut Worker,
    skill: &Skill,
    hours: f64,
    master: Option<Master>,
) -> Result<(), sqlx::Error> {
    let learner = Learner {
        birth: worker.birth,
        now: worker.birth.at_age(worker.age),
        trade: catalogue.trade(worker.profession.to_id()),
    };
    let before = worker.known.clone();
    learn(catalogue, &mut worker.known, skill, hours, &learner, master);

    let alive = kept_alive(catalogue, skill);
    let changed: Vec<(i16, f64)> = worker
        .known
        .iter()
        .map(|(&id, &hours)| (id, hours))
        .filter(|(id, hours)| before.get(id) != Some(hours) || alive.contains(id))
        .collect();
    sqlx::query(
        "INSERT INTO units.unit_skills
             (unit_id, skill_id, hours, best_hours, last_practiced_at, updated_at)
         SELECT $1, skill, hours, hours, now(), now()
         FROM unnest($2::smallint[], $3::float8[]) AS t(skill, hours)
         ON CONFLICT (unit_id, skill_id) DO UPDATE SET
             hours = EXCLUDED.hours,
             best_hours = greatest(units.unit_skills.best_hours, EXCLUDED.hours),
             last_practiced_at = CASE WHEN EXCLUDED.skill_id = ANY($4) THEN now()
                                      ELSE units.unit_skills.last_practiced_at END,
             updated_at = now()",
    )
    .bind(worker.id as i64)
    .bind(changed.iter().map(|(id, _)| *id).collect::<Vec<_>>())
    .bind(changed.iter().map(|(_, hours)| *hours).collect::<Vec<_>>())
    .bind(&alive)
    .execute(db)
    .await?;
    Ok(())
}

/// Open a trade in the memory of someone, and close the one before. A recruit has none.
pub async fn start_trade(
    db: &mut PgConnection,
    unit_id: u64,
    profession: ProfessionEnum,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE units.unit_professions SET ended_at = now() WHERE unit_id = $1 AND ended_at IS NULL",
    )
    .bind(unit_id as i64)
    .execute(&mut *db)
    .await?;
    if profession != ProfessionEnum::Unknown {
        sqlx::query("INSERT INTO units.unit_professions (unit_id, profession_id) VALUES ($1, $2)")
            .bind(unit_id as i64)
            .bind(profession.to_id())
            .execute(db)
            .await?;
    }
    Ok(())
}
