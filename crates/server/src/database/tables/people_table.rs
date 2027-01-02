//! What people can do: statistics, hours of practice, trades, masters.

use super::{Wound, load_wounds, tools_in_hand};
use shared::combat::Severity;
use shared::goods::Tool;
use shared::people::{
    Catalogue, Condition, Hours, Learner, Master, Skill, Stats, Surroundings, Trait,
    forget, kept_alive, knowledge, learn, level, settings, with_basics,
};
use shared::protocol::people::{Kin, LifeEvent, Memory};
use shared::{ActionTypeEnum, ProfessionEnum};
use serde_json::json;
use sqlx::postgres::PgRow;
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
    /// As it was at the last `feel`.
    pub condition: Condition,
    pub around: Surroundings,
    /// The one in hand.
    pub tool: Option<Tool>,
    pub wound: Option<Wound>,
}

impl Worker {
    pub fn now(&self) -> Stats {
        self.birth.at_age(self.age)
    }

    /// The level that counts at work.
    pub fn knowledge(&self, skill: &Skill) -> f64 {
        knowledge(&self.known, skill, &self.birth, self.age)
    }

    /// How fast their wound lets them work: 1 for someone in good health, 0 for someone in bed.
    pub fn pace(&self) -> f64 {
        self.wound.as_ref().map_or(1.0, |wound| wound.severity.rule().work)
    }

    /// The level of their own practice, for teaching.
    pub fn level(&self, skill: i16) -> f64 {
        level(self.known.get(&skill).copied().unwrap_or(0.0))
    }
}

/// What `surroundings_of` reads, for the unit `u` and its condition `d`.
const AROUND: &str = "
    d.soothed, near.others, near.wrath,
    ARRAY(SELECT t.slug FROM units.unit_traits k JOIN units.traits t ON t.id = k.trait_id
          WHERE k.unit_id = u.id) AS traits,
    EXISTS (SELECT FROM organizations.members WHERE unit_id = u.id) AND NOT EXISTS (
        SELECT FROM organizations.members m JOIN organizations.territory_cells c
               ON c.organization_id = m.organization_id
        WHERE m.unit_id = u.id AND c.cell_q = u.current_cell_q AND c.cell_r = u.current_cell_r
    ) AS away";
/// Those on the same cell as `u`.
const NEAR: &str = "
    CROSS JOIN LATERAL (
        SELECT count(*)::int AS others, coalesce(bool_or(EXISTS (
            SELECT FROM units.unit_traits k JOIN units.traits t ON t.id = k.trait_id
            WHERE k.unit_id = o.id AND t.slug = 'wrath')), false) AS wrath
        FROM units.units o
        WHERE o.current_chunk_x = u.current_chunk_x AND o.current_chunk_y = u.current_chunk_y
          AND o.current_cell_q = u.current_cell_q AND o.current_cell_r = u.current_cell_r
          AND o.id <> u.id) near";

/// Seconds after the end of a round when it is clear that the server was stopped.
const LATE: i64 = 5;

/// Count in fatigue and stress the hours gone by since the last time, at work or not. Call it each
/// time someone begins or leaves a work, and before reading how they are.
pub async fn feel(db: &mut PgConnection, ids: &[u64], speed: u64) -> Result<(), sqlx::Error> {
    let ids: Vec<i64> = ids.iter().map(|&id| id as i64).collect();
    // Someone whose round ended while the server was stopped worked until its end only.
    let query = format!(
        "SELECT u.id, s.vigor, s.dexterity, s.perception, s.mind, s.will, s.presence,
                (extract(epoch FROM now() - u.born_at) / 86400)::float8 AS days,
                d.happiness, d.fatigue, d.stress, d.resting, a.id IS NOT NULL AS works,
                (extract(epoch FROM until.at - d.felt_at) / 3600)::float8 AS hours,
                extract(epoch FROM until.at)::float8 AS until, {AROUND}
         FROM units.units u
         JOIN units.unit_base_stats s ON s.unit_id = u.id
         JOIN units.unit_derived_stats d ON d.unit_id = u.id
         LEFT JOIN actions.scheduled_actions a ON a.id = u.working_on_action_id
              AND a.status_id IN (1, 2) AND a.action_type_id = ANY($2)
         CROSS JOIN LATERAL (SELECT greatest(d.felt_at,
              CASE WHEN a.completion_time < extract(epoch FROM now()) - $3
                   THEN to_timestamp(a.completion_time) ELSE now() END) AS at) until
         {NEAR}
         WHERE u.id = ANY($1) ORDER BY u.id FOR UPDATE OF d",
    );
    let rows = sqlx::query(&query)
    .bind(&ids)
    .bind(ActionTypeEnum::WORKS.map(ActionTypeEnum::to_id).to_vec())
    .bind(LATE)
    .fetch_all(&mut *db)
    .await?;

    let (mut who, mut until) = (vec![], vec![]);
    let (mut fatigue, mut stress, mut crisis) = (vec![], vec![], vec![]);
    for row in &rows {
        let age = row.get::<f64, _>("days") / settings::DAYS_PER_YEAR;
        let mut condition = condition_of(row);
        let hours = row.get::<f64, _>("hours") * speed as f64;
        let now = birth_of(row).at_age(age);
        let in_crisis = condition.pass(hours, row.get("works"), &now, &surroundings_of(row));
        crisis.push(in_crisis / 24.0);
        who.push(row.get::<i64, _>("id"));
        fatigue.push(condition.fatigue);
        stress.push(condition.stress);
        until.push(row.get::<f64, _>("until"));
    }
    sqlx::query(
        "UPDATE units.unit_derived_stats d
         SET fatigue = t.fatigue, stress = t.stress, felt_at = to_timestamp(t.until),
             crisis_days = d.crisis_days + t.crisis
         FROM unnest($1::bigint[], $2::float8[], $3::float8[], $4::float8[], $5::float8[])
              AS t(id, fatigue, stress, until, crisis)
         WHERE d.unit_id = t.id",
    )
    .bind(&who)
    .bind(&fatigue)
    .bind(&stress)
    .bind(&until)
    .bind(&crisis)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) fn birth_of(row: &PgRow) -> Stats {
    Stats {
        vigor: row.get("vigor"),
        dexterity: row.get("dexterity"),
        perception: row.get("perception"),
        mind: row.get("mind"),
        will: row.get("will"),
        presence: row.get("presence"),
    }
}

fn condition_of(row: &PgRow) -> Condition {
    Condition {
        happiness: row.get("happiness"),
        fatigue: row.get("fatigue"),
        stress: row.get("stress"),
        resting: row.get("resting"),
    }
}

fn surroundings_of(row: &PgRow) -> Surroundings {
    let traits: Vec<String> = row.get("traits");
    Surroundings {
        character: traits.iter().filter_map(|slug| Trait::from_slug(slug)).collect(),
        soothed: row.get("soothed"),
        others: row.get("others"),
        wrath: row.get("wrath"),
        away: row.get("away"),
    }
}

pub async fn load_workers(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    ids: &[u64],
) -> Result<Vec<Worker>, sqlx::Error> {
    let ids: Vec<i64> = ids.iter().map(|&id| id as i64).collect();
    let query = format!(
        "SELECT u.id, u.first_name || ' ' || u.last_name AS name, u.profession_id,
                s.vigor, s.dexterity, s.perception, s.mind, s.will, s.presence,
                (extract(epoch FROM now() - u.born_at) / 86400)::float8 AS days,
                EXISTS (SELECT FROM units.mentorships m
                        WHERE m.master_id = u.id AND m.ended_at IS NULL) AS teaches,
                d.happiness, d.fatigue, d.stress, d.resting, {AROUND}
         FROM units.units u JOIN units.unit_base_stats s ON s.unit_id = u.id
         JOIN units.unit_derived_stats d ON d.unit_id = u.id
         {NEAR}
         WHERE u.id = ANY($1) ORDER BY u.id",
    );
    let rows = sqlx::query(&query)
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
            birth: birth_of(row),
            known: Hours::new(),
            teaches: row.get("teaches"),
            condition: condition_of(row),
            around: surroundings_of(row),
            tool: None,
            wound: None,
        })
        .collect();
    for tool in tools_in_hand(&mut *db, &ids).await? {
        if let Some(worker) = workers.iter_mut().find(|worker| Some(worker.id) == tool.holder) {
            worker.tool = Some(tool);
        }
    }

    for wound in load_wounds(&mut *db, &ids).await? {
        if let Some(worker) = workers.iter_mut().find(|worker| worker.id == wound.unit_id as u64) {
            worker.wound = Some(wound);
        }
    }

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
            let pace = worker.around.character.forgetting();
            worker.known.insert(skill, forget(hours, best, idle, apply, pace));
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
        now: worker.now(),
        trade: catalogue.trade(worker.profession.to_id()),
        character: worker.around.character,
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
            .execute(&mut *db)
            .await?;
        remember(db, unit_id, LifeEvent::Trade(profession)).await?;
    }
    Ok(())
}

/// Keep an event of someone's life. Never modified afterwards.
pub async fn remember(
    db: &mut PgConnection,
    unit_id: u64,
    event: LifeEvent,
) -> Result<(), sqlx::Error> {
    let (kind, data) = match event {
        LifeEvent::Arrival => ("arrival", json!({})),
        LifeEvent::Trade(trade) => ("trade", json!({ "profession_id": trade.to_id() })),
        LifeEvent::Masterpiece { item, quality } => {
            ("masterpiece", json!({ "item_id": item, "quality": quality.round() }))
        }
        LifeEvent::Crisis(mark) => ("crisis", json!({ "trait": mark.slug() })),
        LifeEvent::Cured(affliction) => ("cured", json!({ "trait": affliction.slug() })),
        LifeEvent::Birth => ("birth", json!({})),
        LifeEvent::Grown => ("grown", json!({})),
        LifeEvent::Couple(name) => ("couple", json!({ "name": name })),
        LifeEvent::Child(name) => ("child", json!({ "name": name })),
        LifeEvent::Grief(name) => ("grief", json!({ "name": name })),
        LifeEvent::Fight { foe, count, won, wound } => {
            ("fight", json!({ "foe": foe, "count": count, "won": won, "wound": wound }))
        }
        LifeEvent::Duel { rival, won, wound } => ("duel", json!({ "name": rival, "won": won, "wound": wound })),
        LifeEvent::Battle { against, won, wound } => {
            ("battle", json!({ "name": against, "won": won, "wound": wound }))
        }
    };
    sqlx::query("INSERT INTO units.life_events (unit_id, kind, data) VALUES ($1, $2, $3::jsonb)")
        .bind(unit_id as i64)
        .bind(kind)
        .bind(data.to_string())
        .execute(db)
        .await?;
    Ok(())
}

/// What these people remember, the most recent first, up to `most` events each.
pub async fn load_stories(
    db: &mut PgConnection,
    ids: &[u64],
    most: i64,
) -> Result<Vec<(u64, Memory)>, sqlx::Error> {
    let events = sqlx::query(
        "SELECT u.id, extract(epoch FROM e.at)::bigint AS at, e.kind,
                (e.data->>'profession_id')::smallint AS trade, (e.data->>'item_id')::int AS item,
                (e.data->>'quality')::float8 AS quality, e.data->>'trait' AS mark,
                e.data->>'name' AS name, e.data->>'foe' AS foe, (e.data->>'count')::smallint AS count,
                (e.data->>'won')::boolean AS won, (e.data->>'wound')::varchar AS wound
         FROM unnest($1::bigint[]) AS u(id) CROSS JOIN LATERAL (
             SELECT * FROM units.life_events WHERE unit_id = u.id
             ORDER BY at DESC, id DESC LIMIT $2) e",
    )
    .bind(ids.iter().map(|&id| id as i64).collect::<Vec<_>>())
    .bind(most)
    .fetch_all(db)
    .await?;
    let read = |row: &PgRow| {
        let mark = || Trait::from_slug(&row.get::<Option<String>, _>("mark")?);
        let name = || row.get::<Option<String>, _>("name");
        let event = match row.get::<&str, _>("kind") {
            "arrival" => LifeEvent::Arrival,
            "trade" => {
                LifeEvent::Trade(ProfessionEnum::from_id(row.get::<Option<i16>, _>("trade")?)?)
            }
            "masterpiece" => LifeEvent::Masterpiece {
                item: row.get::<Option<i32>, _>("item")?,
                quality: row.get::<Option<f64>, _>("quality")?,
            },
            "crisis" => LifeEvent::Crisis(mark()?),
            "cured" => LifeEvent::Cured(mark()?),
            "birth" => LifeEvent::Birth,
            "grown" => LifeEvent::Grown,
            "couple" => LifeEvent::Couple(name()?),
            "child" => LifeEvent::Child(name()?),
            "grief" => LifeEvent::Grief(name()?),
            "fight" => LifeEvent::Fight {
                foe: row.get::<Option<String>, _>("foe")?,
                count: row.get::<Option<i16>, _>("count")? as u16,
                won: row.get::<Option<bool>, _>("won")?,
                wound: row.get::<Option<Severity>, _>("wound")?,
            },
            "duel" => LifeEvent::Duel {
                rival: name()?,
                won: row.get::<Option<bool>, _>("won")?,
                wound: row.get::<Option<Severity>, _>("wound")?,
            },
            "battle" => LifeEvent::Battle {
                against: name()?,
                won: row.get::<Option<bool>, _>("won")?,
                wound: row.get::<Option<Severity>, _>("wound")?,
            },
            _ => return None,
        };
        let at = row.get::<i64, _>("at") as u64;
        Some((row.get::<i64, _>("id") as u64, Memory { at, event }))
    };
    Ok(events.iter().filter_map(read).collect())
}

/// What someone is born with, and the state they start in.
pub async fn write_birth(
    db: &mut PgConnection,
    unit_id: i64,
    stats: &Stats,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO units.unit_base_stats
             (unit_id, vigor, dexterity, perception, mind, will, presence)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(unit_id)
    .bind(stats.vigor)
    .bind(stats.dexterity)
    .bind(stats.perception)
    .bind(stats.mind)
    .bind(stats.will)
    .bind(stats.presence)
    .execute(&mut *db)
    .await?;
    sqlx::query("INSERT INTO units.unit_derived_stats (unit_id) VALUES ($1)")
        .bind(unit_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn give_traits(
    db: &mut PgConnection,
    unit_id: u64,
    traits: &[Trait],
) -> Result<(), sqlx::Error> {
    let slugs: Vec<&str> = traits.iter().map(|one| one.slug()).collect();
    sqlx::query(
        "INSERT INTO units.unit_traits (unit_id, trait_id)
         SELECT $1, id FROM units.traits WHERE slug = ANY($2) ON CONFLICT DO NOTHING",
    )
    .bind(unit_id as i64)
    .bind(slugs)
    .execute(db)
    .await?;
    Ok(())
}

/// The people of a domain and their families: children, partners, parents and grandparents, the
/// dead too.
pub async fn load_kin(
    db: &mut PgConnection,
    domain: i64,
    lord: i64,
) -> Result<Vec<Kin>, sqlx::Error> {
    let rows = sqlx::query(
        "WITH here AS (
             SELECT u.* FROM units.units u WHERE u.id = $2 OR u.id IN (
                 SELECT unit_id FROM organizations.members WHERE organization_id = $1)),
         parents AS (SELECT u.* FROM units.units u WHERE u.id IN (
             SELECT father_id FROM here UNION SELECT mother_id FROM here)),
         kin AS (
             SELECT id FROM here UNION SELECT id FROM parents
             UNION SELECT father_id FROM parents UNION SELECT mother_id FROM parents
             UNION SELECT partner_id FROM here UNION SELECT partner_id FROM parents
             UNION SELECT u.id FROM units.units u JOIN here ON here.id IN (u.father_id, u.mother_id))
         SELECT u.id, u.first_name, u.last_name, u.avatar_url, u.died_at IS NOT NULL AS dead,
                (extract(epoch FROM coalesce(u.died_at, now()) - u.born_at) / 86400)::float8 AS days,
                u.father_id, u.mother_id, u.partner_id,
                s.vigor, s.dexterity, s.perception, s.mind, s.will, s.presence,
                ARRAY(SELECT t.slug FROM units.unit_traits k JOIN units.traits t ON t.id = k.trait_id
                      WHERE k.unit_id = u.id AND t.kind = 'trait' ORDER BY t.id) AS traits,
                ARRAY(SELECT k.inherited_from FROM units.unit_traits k
                      JOIN units.traits t ON t.id = k.trait_id
                      WHERE k.unit_id = u.id AND t.kind = 'trait' ORDER BY t.id) AS origins
         FROM units.units u JOIN units.unit_base_stats s ON s.unit_id = u.id
         WHERE u.id IN (SELECT id FROM kin) ORDER BY u.born_at, u.id",
    )
    .bind(domain)
    .bind(lord)
    .fetch_all(db)
    .await?;
    let id = |row: &PgRow, which: &str| row.get::<Option<i64>, _>(which).map(|id| id as u64);
    let read = |row: &PgRow| Kin {
        id: row.get::<i64, _>("id") as u64,
        first_name: row.get("first_name"),
        last_name: row.get("last_name"),
        avatar_url: row.get("avatar_url"),
        age: row.get::<f64, _>("days") / settings::DAYS_PER_YEAR,
        dead: row.get("dead"),
        father: id(row, "father_id"),
        mother: id(row, "mother_id"),
        partner: id(row, "partner_id"),
        stats: birth_of(row),
        traits: row
            .get::<Vec<String>, _>("traits")
            .iter()
            .zip(row.get::<Vec<Option<i64>>, _>("origins"))
            .filter_map(|(slug, from)| Some((Trait::from_slug(slug)?, from.map(|id| id as u64))))
            .collect(),
    };
    Ok(rows.iter().map(read).collect())
}
